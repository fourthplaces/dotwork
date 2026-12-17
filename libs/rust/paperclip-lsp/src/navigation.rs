//! Hover, Go-to-Definition, PrepareRename, and Cross-File Rename for Paperclip v2 (`.pc`) files.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::serialize::format_expr;
use paperclip::{
    apply_graph_op, extract_discriminated_union, infer_component_interface, parse_document,
    serialize_document, ChildNode, ComponentDecl, Document, ElementNode, Expr, GraphMutationOp,
    NamespaceDecl, PcGraph, PropDecl, RefPath, Span, StyleBlock, TokenDecl, TriggerDecl, TypeDecl,
    TypeExpr, VariantDecl, VariantKind,
};

use crate::protocol::{
    Hover, Location, MarkupContent, Position, PrepareRenameResponse, Range, TextEdit, WorkspaceEdit,
};
use crate::text_index::{
    dotted_path_at, find_ident_in_slice, is_ident_char, is_valid_pc_ident, normalize_path,
    LineIndex,
};
use crate::workspace::Workspace;

// ---------------------------------------------------------------------------
// Hover (`textDocument/hover`)
// ---------------------------------------------------------------------------

pub fn hover(ws: &mut Workspace, doc_path: &str, pos: Position) -> Option<Hover> {
    let norm = normalize_path(doc_path);
    let open = ws.open_docs.get(&norm)?.clone();
    let offset = open.index.offset_at(&open.text, pos);
    let graph = ws.load_graph_tolerant(&norm)?;
    let doc = graph.documents.get(&norm)?;

    // 1. Hover on an import path string `"./themes/midnight.pc"`
    for imp in &doc.imports {
        if offset >= imp.span.start && offset <= imp.span.end {
            if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(&norm, &imp.namespace) {
                let md = format!(
                    "**Import `{}`** (`{}`)\n\nTarget: `{}` · {} tokens · {} styles · {} components",
                    imp.namespace,
                    imp.path,
                    imp_doc.effective_target(),
                    imp_doc.tokens.len(),
                    imp_doc.styles.len(),
                    imp_doc.components.len()
                );
                let _ = imp_file;
                return Some(Hover {
                    contents: MarkupContent::markdown(md),
                    range: Some(open.index.range_for_span(&open.text, imp.span)),
                });
            }
        }
    }

    let (full_start, full_end, full_path, _seg_idx, _seg_start, _seg_end) =
        dotted_path_at(&open.text, offset)?;
    let full_range = open.index.range_for_bytes(&open.text, full_start, full_end);
    let ref_path = RefPath {
        segments: full_path.split('.').map(str::to_string).collect(),
    };
    let line_str = open.index.line_str(&open.text, pos.line as usize);
    let line_start = open.index.line_start(pos.line as usize);
    let col_in_line = full_start.saturating_sub(line_start);
    let before_on_line = &line_str[..col_in_line.min(line_str.len())];

    // 2. Style mixin reference (`style extends web.panelSurface`) or local style decl
    if before_on_line.contains("extends") && before_on_line.contains("style") {
        if let Some((owner, st)) = graph.resolve_style_mixin(&norm, &ref_path) {
            return Some(Hover {
                contents: MarkupContent::markdown(format_style_hover(&full_path, &owner, st)),
                range: Some(full_range),
            });
        }
    }
    if let Some(st) = find_local_style_at(doc, offset) {
        let name = st.name.as_deref().unwrap_or("style");
        return Some(Hover {
            contents: MarkupContent::markdown(format_style_hover(name, &norm, st)),
            range: Some(full_range),
        });
    }

    // 3. Token reference (`var(midnight.hot2)`, bare `theme.ink`, or local token declaration)
    if let Some((owner, tok)) = graph.resolve_token(&norm, &ref_path) {
        return Some(Hover {
            contents: MarkupContent::markdown(format_token_hover(
                &graph, &norm, &owner, &full_path, tok,
            )),
            range: Some(full_range),
        });
    }
    if let Some(tok) = find_local_token_at(doc, offset) {
        return Some(Hover {
            contents: MarkupContent::markdown(format_token_hover(
                &graph, &norm, &norm, &tok.name, tok,
            )),
            range: Some(full_range),
        });
    }

    // 4. Component reference or declaration (`HeroCard`, `currents.Currents`, `BadgePill`)
    let (comp_ns, comp_name) = match ref_path.segments.as_slice() {
        [single] => (None, single.as_str()),
        [ns, name] => (Some(ns.as_str()), name.as_str()),
        _ => (None, ""),
    };
    if !comp_name.is_empty() {
        if let Some((owner, comp)) = graph.resolve_component(&norm, comp_ns, comp_name) {
            return Some(Hover {
                contents: MarkupContent::markdown(format_component_hover(&graph, &owner, comp)),
                range: Some(full_range),
            });
        }
    }

    // 5. Trigger reference (`trigger { web.interactive }`)
    if let Some((owner, tr)) = graph.resolve_trigger(&norm, &ref_path) {
        return Some(Hover {
            contents: MarkupContent::markdown(format_trigger_hover(&full_path, &owner, tr)),
            range: Some(full_range),
        });
    }

    // 6. Document variant (`light`, `theme.light`)
    if let Some((owner, dv)) = graph.resolve_doc_variant(&norm, &ref_path) {
        let mut md = format!(
            "```paperclip\n{}variant {}\n```\nDeclared in `{owner}`",
            if dv.is_public { "public " } else { "" },
            dv.name
        );
        if let Some(ref d) = dv.doc {
            if !d.text.trim().is_empty() {
                md.push_str(&format!("\n\n{}", d.text.trim()));
            }
        }
        return Some(Hover {
            contents: MarkupContent::markdown(md),
            range: Some(full_range),
        });
    }

    // 6b. Named `type` declaration (`Layout`, `Border`, `types.Border`)
    if let Some((owner, td)) = graph.resolve_type(&norm, &ref_path) {
        return Some(Hover {
            contents: MarkupContent::markdown(format_type_hover(&graph, &owner, td)),
            range: Some(full_range),
        });
    }

    // 7. Enclosing component's variant, prop, or typed prop member path (`layout.gap`, `border.width`)
    if let Some(comp) = enclosing_component(doc, offset) {
        if let Some(v) = find_component_variant(comp, &full_path) {
            return Some(Hover {
                contents: MarkupContent::markdown(format_variant_hover(&comp.name, v)),
                range: Some(full_range),
            });
        }
        if let Some((pns, prop)) = find_component_prop(comp, &full_path) {
            return Some(Hover {
                contents: MarkupContent::markdown(format_prop_hover(
                    &graph, &norm, &comp.name, pns, prop,
                )),
                range: Some(full_range),
            });
        }
        if ref_path.segments.len() >= 2 {
            if let Some(md) = format_prop_member_hover(&graph, &norm, comp, &ref_path.segments) {
                return Some(Hover {
                    contents: MarkupContent::markdown(md),
                    range: Some(full_range),
                });
            }
        }
    }

    // 8. Style mixin fallback (outside explicit `extends` check)
    if let Some((owner, st)) = graph.resolve_style_mixin(&norm, &ref_path) {
        return Some(Hover {
            contents: MarkupContent::markdown(format_style_hover(&full_path, &owner, st)),
            range: Some(full_range),
        });
    }

    // 9. Built-in Paperclip keyword / portable trigger / lifecycle pose hover docs
    if let Some(md) = builtin_keyword_hover(&full_path, before_on_line) {
        return Some(Hover {
            contents: MarkupContent::markdown(md),
            range: Some(full_range),
        });
    }

    None
}

fn builtin_keyword_hover(word: &str, before_on_line: &str) -> Option<String> {
    match word {
        "global" if before_on_line.contains("style") => Some(
            "```paperclip\nstyle global \"<target>\" { ... }\n```\n\n\
             Explicitly pierces Paperclip encapsulation for unowned descendants (slotted prose/markdown or third-party widgets).\n\n\
             - **HTML:** lowers into `@layer pc.inner { .Host :where(<target>) { ... } }` (zero specificity, never clobbers nested Paperclip components).\n\
             - **SwiftUI / Compose:** validated against each target's supported descendant controls (e.g. `Button`, `TextField`, `Text`, `Link`).\n\
             - **Lint:** audited by `style-global-escape` (`[paperclip.lint] global_style_allowed_in`)."
                .to_string(),
        ),
        "enter" if before_on_line.contains("variant") || before_on_line.contains("transition") => {
            Some(
                "```paperclip\nstyle variant enter { ... }\ntransition enter -> open { duration: 0.18s; easing: easeOut }\n```\n\n\
                 Lifecycle entry pose. On `target html`, lowers to `@starting-style` strictly after active rules plus `transition-behavior: allow-discrete`."
                    .to_string(),
            )
        }
        "open" if before_on_line.contains("variant") || before_on_line.contains("trigger") || before_on_line.contains("transition") => {
            Some("Built-in portable trigger `open` — lowers to `:open` / `[open]` on `target html`.".to_string())
        }
        "focusWithin" => {
            Some("Built-in portable trigger `focusWithin` — lowers to `:focus-within` on `target html`.".to_string())
        }
        "disabled" if before_on_line.contains("variant") || before_on_line.contains("trigger") => {
            Some("Built-in portable trigger `disabled` — lowers to `:disabled` on `target html`.".to_string())
        }
        "checked" if before_on_line.contains("variant") || before_on_line.contains("trigger") => {
            Some("Built-in portable trigger `checked` — lowers to `:checked` on `target html`.".to_string())
        }
        "prefer" => Some(
            "```paperclip\nheight: prefer(100dvh, fallback: 100vh)\n```\n\n\
             Preferred-first progressive value matching Paperclip's `glass(fallback: ...)` convention. \
             On `target html`, emits the fallback declaration first and the preferred value last so modern browsers use the preferred value. \
             On `target swiftui` / `target compose`, resolves cleanly to a native value."
                .to_string(),
        ),
        _ => None,
    }
}

fn format_token_hover(
    graph: &PcGraph,
    from_file: &str,
    owner_file: &str,
    display_path: &str,
    tok: &TokenDecl,
) -> String {
    let raw = format_expr(&tok.value);
    let resolved = graph.resolve_expr(owner_file, &tok.value);
    let resolved_str = format_expr(&resolved);

    let mut md = format!(
        "```paperclip\n{}token {} = {}\n```",
        if tok.is_public { "public " } else { "" },
        tok.name,
        resolved_str
    );
    if raw != resolved_str {
        md.push_str(&format!("\n\nRaw expression: `{raw}`"));
    }
    if display_path != tok.name {
        md.push_str(&format!("\n\nReference: `{display_path}`"));
    }
    md.push_str(&format!("\n\nDeclared in `{owner_file}`"));

    // Show variant overrides (e.g. `light: #f4f5f7`) if any exist in the graph.
    let mut overrides = Vec::new();
    for (ov_file, block) in graph.collect_all_token_variants() {
        for ov in &block.overrides {
            if let Some((t_file, t_decl)) = graph.resolve_token(&ov_file, &ov.target) {
                if t_file == owner_file && t_decl.name == tok.name {
                    let combo = block
                        .variant_combos
                        .iter()
                        .map(|c| {
                            c.iter()
                                .map(|p| p.display())
                                .collect::<Vec<_>>()
                                .join(" + ")
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let val = format_expr(&graph.resolve_expr(&ov_file, &ov.value));
                    overrides.push(format!("- `{combo}`: `{val}`"));
                }
            }
        }
    }
    if !overrides.is_empty() {
        md.push_str("\n\n**Variant overrides:**\n");
        md.push_str(&overrides.join("\n"));
    }

    if let Some(ref d) = tok.doc {
        if !d.text.trim().is_empty() {
            md.push_str(&format!("\n\n{}", d.text.trim()));
        }
    }
    let _ = from_file;
    md
}

fn format_component_hover(graph: &PcGraph, owner_file: &str, comp: &ComponentDecl) -> String {
    let mut deps = BTreeMap::new();
    let iface = infer_component_interface(graph, owner_file, comp, None, &mut deps, 0);
    let target = graph
        .documents
        .get(owner_file)
        .map(|d| d.effective_target())
        .unwrap_or("html");
    let mut md = format!(
        "```paperclip\n{}component {}  // target {target}\n```",
        if comp.is_public { "public " } else { "" },
        comp.name
    );
    if let Some(ref d) = comp.doc {
        if !d.text.trim().is_empty() {
            md.push_str(&format!("\n\n{}", d.text.trim()));
        }
    }
    if !iface.props.is_empty() {
        md.push_str("\n\n**Props:**\n");
        for p in iface.props.iter().take(12) {
            let def = p
                .default_value
                .as_ref()
                .map(|v| format!(" = `{v}`"))
                .unwrap_or_default();
            md.push_str(&format!("- `{}`: `{}`{def}\n", p.id, p.type_name));
        }
        if iface.props.len() > 12 {
            md.push_str(&format!("- *…and {} more*\n", iface.props.len() - 12));
        }
    }
    if !comp.variants.is_empty() {
        md.push_str("\n**Variants:** ");
        let vs: Vec<String> = comp
            .variants
            .iter()
            .map(|v| match &v.kind {
                VariantKind::Boolean { name, .. } => format!("`{name}`"),
                VariantKind::Exclusive { group, states, .. } => {
                    format!("`{group} = {}`", states.join(" | "))
                }
            })
            .collect();
        md.push_str(&vs.join(", "));
    }
    if !iface.slots.is_empty() {
        let slots: Vec<String> = iface.slots.iter().map(|s| format!("`{}`", s.name)).collect();
        md.push_str(&format!("\n\n**Slots:** {}", slots.join(", ")));
    }
    md.push_str(&format!("\n\nDeclared in `{owner_file}`"));
    md
}

fn format_type_hover(graph: &PcGraph, owner_file: &str, td: &TypeDecl) -> String {
    let vis = if td.is_public { "public " } else { "" };
    let mut md = format!(
        "```paperclip\n{vis}type {} = {}\n```",
        td.name,
        td.ty.format_inline()
    );
    if let Some(ref d) = td.doc {
        if !d.text.trim().is_empty() {
            md.push_str(&format!("\n\n{}", d.text.trim()));
        }
    }
    match &td.ty {
        TypeExpr::Record { fields } if !fields.is_empty() => {
            md.push_str("\n\n**Fields:**\n");
            for f in fields {
                let opt = if f.optional { "?" } else { "" };
                md.push_str(&format!("- `{}{opt}`: `{}`\n", f.name, f.ty.format_inline()));
            }
        }
        TypeExpr::Union { variants } => {
            if let Some(du) = extract_discriminated_union(graph, owner_file, variants) {
                md.push_str(&format!(
                    "\n\n**Discriminated union** on `{}`:\n",
                    du.discriminator
                ));
                for (tag, _, fields) in &du.branches {
                    let fs: Vec<String> = fields
                        .iter()
                        .filter(|f| f.name != du.discriminator)
                        .map(|f| format!("{}: {}", f.name, f.ty.format_inline()))
                        .collect();
                    md.push_str(&format!("- `\"{tag}\"` → `{{ {} }}`\n", fs.join(", ")));
                }
            }
        }
        _ => {}
    }
    md.push_str(&format!("\nDeclared in `{owner_file}`"));
    md
}

fn format_prop_member_hover(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    segments: &[String],
) -> Option<String> {
    let head = segments.first()?;
    let (_, prop) = find_component_prop(comp, head)?;
    let mut cur_file = file.to_string();
    let mut cur_ty = prop.type_expr.as_ref()?.clone();
    let mut optional_seen = prop.optional;

    for seg in &segments[1..] {
        let (owner, resolved) = graph.resolve_type_expr(&cur_file, &cur_ty)?;
        let unwrapped = match resolved {
            TypeExpr::Optional { inner } => {
                optional_seen = true;
                let (o2, r2) = graph.resolve_type_expr(&owner, &inner)?;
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
                let field = fields.iter().find(|f| f.name == *seg)?;
                if field.optional {
                    optional_seen = true;
                }
                cur_ty = field.ty.clone();
            }
            TypeExpr::Union { variants } => {
                let du = extract_discriminated_union(graph, &cur_file, &variants)?;
                let mut matched_ty: Option<(String, TypeExpr, bool)> = None;
                for (_, arm_file, fields) in &du.branches {
                    if let Some(f) = fields.iter().find(|f| f.name == *seg) {
                        matched_ty = Some((arm_file.clone(), f.ty.clone(), f.optional));
                        break;
                    }
                }
                let (arm_file, fty, fopt) = matched_ty?;
                cur_file = arm_file;
                if fopt {
                    optional_seen = true;
                }
                cur_ty = fty;
            }
            _ => return None,
        }
    }

    let path_str = segments.join(".");
    let opt_note = if optional_seen { " *(optional — narrow via `variant ... trigger`)*" } else { "" };
    Some(format!(
        "```paperclip\n{path_str}: {}\n```\nField on `{}.{head}`{opt_note}",
        cur_ty.format_inline(),
        comp.name
    ))
}

fn format_style_hover(display_name: &str, owner_file: &str, st: &StyleBlock) -> String {
    let mut lines = Vec::new();
    let vis = if st.is_public { "public " } else { "" };
    let ext = if st.extends.is_empty() {
        String::new()
    } else {
        format!(
            " extends {}",
            st.extends
                .iter()
                .map(|e| e.display())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    lines.push(format!("{vis}style {display_name}{ext} {{"));
    for d in &st.declarations {
        lines.push(format!("  {}: {}", d.name, format_expr(&d.value)));
    }
    lines.push("}".to_string());
    format!(
        "```paperclip\n{}\n```\nDeclared in `{owner_file}`",
        lines.join("\n")
    )
}

fn format_trigger_hover(display_name: &str, owner_file: &str, tr: &TriggerDecl) -> String {
    let vis = if tr.is_public { "public " } else { "" };
    format!(
        "```paperclip\n{vis}trigger {display_name} ({} rule(s))\n```\nDeclared in `{owner_file}`",
        tr.combos.len()
    )
}

fn format_variant_hover(comp_name: &str, v: &VariantDecl) -> String {
    match &v.kind {
        VariantKind::Boolean { name, .. } => {
            format!("```paperclip\nvariant {name}\n```\nBoolean variant on component `{comp_name}`.")
        }
        VariantKind::Exclusive {
            group,
            states,
            initial,
            ..
        } => format!(
            "```paperclip\nvariant {group} = {}\n```\nExclusive variant group on `{comp_name}` (initial: `{initial}`).",
            states.join(" | ")
        ),
    }
}

fn format_prop_hover(
    graph: &PcGraph,
    file: &str,
    comp_name: &str,
    ns: Option<&str>,
    prop: &PropDecl,
) -> String {
    let ty = graph.infer_prop_type(file, prop);
    let full = match ns {
        Some(n) => format!("{n}.{}", prop.name),
        None => prop.name.clone(),
    };
    let def = prop
        .default
        .as_ref()
        .map(|e| format!(" = {}", format_expr(&graph.resolve_expr(file, e))))
        .unwrap_or_default();
    format!("```paperclip\nprop {full}: {ty}{def}\n```\nProperty of component `{comp_name}`.")
}

// ---------------------------------------------------------------------------
// Go-to-Definition (`textDocument/definition`)
// ---------------------------------------------------------------------------

pub fn goto_definition(ws: &mut Workspace, doc_path: &str, pos: Position) -> Option<Location> {
    let norm = normalize_path(doc_path);
    let open = ws.open_docs.get(&norm)?.clone();
    let offset = open.index.offset_at(&open.text, pos);
    let graph = ws.load_graph_tolerant(&norm)?;
    let doc = graph.documents.get(&norm)?;

    // 1. Clicking on an `import "./path.pc" as alias` or `import "@pkg/mod" as alias` statement -> jump to target file
    for imp in &doc.imports {
        if offset >= imp.span.start && offset <= imp.span.end {
            let target = graph.resolve_import_path(&norm, imp);
            return Some(Location {
                uri: ws.uri_for_path(&target),
                range: Range::point(0, 0),
            });
        }
    }

    let (full_start, _full_end, full_path, seg_idx, _seg_start, _seg_end) =
        dotted_path_at(&open.text, offset)?;
    let ref_path = RefPath {
        segments: full_path.split('.').map(str::to_string).collect(),
    };

    // If cursor is specifically on the import alias segment `alias` in `alias.something`, jump to imported file!
    if ref_path.segments.len() >= 2 && seg_idx == 0 {
        if let Some((imp_file, _)) = graph.resolve_import_doc(&norm, &ref_path.segments[0]) {
            return Some(Location {
                uri: ws.uri_for_path(&imp_file),
                range: Range::point(0, 0),
            });
        }
    }

    let line_str = open.index.line_str(&open.text, pos.line as usize);
    let line_start = open.index.line_start(pos.line as usize);
    let col_in_line = full_start.saturating_sub(line_start);
    let before_on_line = &line_str[..col_in_line.min(line_str.len())];

    // 2. Style mixin (`extends web.panelSurface`)
    if before_on_line.contains("extends") {
        if let Some((owner, st)) = graph.resolve_style_mixin(&norm, &ref_path) {
            return location_for_symbol(ws, &owner, st.span, st.name.as_deref().unwrap_or("style"));
        }
    }

    // 3. Token (`var(midnight.hot2)`, bare `theme.ink`, `midnight.cyan.ink`)
    if let Some((owner, tok)) = graph.resolve_token(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, tok.span, &tok.name);
    }

    // 4. Component (`HeroCard`, `currents.Currents`, `BadgePill`)
    let (comp_ns, comp_name) = match ref_path.segments.as_slice() {
        [single] => (None, single.as_str()),
        [ns, name] => (Some(ns.as_str()), name.as_str()),
        _ => (None, ""),
    };
    if !comp_name.is_empty() {
        if let Some((owner, comp)) = graph.resolve_component(&norm, comp_ns, comp_name) {
            return location_for_symbol(ws, &owner, comp.span, &comp.name);
        }
    }

    // 5. Trigger (`trigger { web.interactive }`)
    if let Some((owner, tr)) = graph.resolve_trigger(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, tr.span, &tr.name);
    }

    // 6. Document variant (`light`, `theme.light`)
    if let Some((owner, dv)) = graph.resolve_doc_variant(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, dv.span, &dv.name);
    }

    // 6b. Named `type` declaration (`Layout`, `Border`, `types.Border`)
    if let Some((owner, td)) = graph.resolve_type(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, td.span, &td.name);
    }

    // 7. Named transition
    if let Some((owner, tr)) = graph.resolve_transition(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, tr.span, &tr.name);
    }

    // 8. Style mixin (fallback)
    if let Some((owner, st)) = graph.resolve_style_mixin(&norm, &ref_path) {
        return location_for_symbol(ws, &owner, st.span, st.name.as_deref().unwrap_or("style"));
    }

    // 9. Component-local variant, prop, or typed prop member path (`layout.gap` -> `prop layout`)
    if let Some(comp) = enclosing_component(doc, offset) {
        if let Some(v) = find_component_variant(comp, &full_path) {
            return location_for_symbol(ws, &norm, v.span, &full_path);
        }
        if let Some((_, prop)) = find_component_prop(comp, &full_path) {
            return location_for_symbol(ws, &norm, prop.span, &prop.name);
        }
        if ref_path.segments.len() >= 2 {
            if let Some((_, prop)) = find_component_prop(comp, &ref_path.segments[0]) {
                return location_for_symbol(ws, &norm, prop.span, &prop.name);
            }
        }
    }

    // 10. Component call argument prop/variant (`HeroCard(title: "...")` -> jumps to `prop title`)
    if let Some((target_file, target_comp)) = find_called_component_on_line(&graph, &norm, line_str)
    {
        if let Some((_, prop)) = find_component_prop(target_comp, &full_path) {
            return location_for_symbol(ws, &target_file, prop.span, &prop.name);
        }
        if let Some(v) = find_component_variant(target_comp, &full_path) {
            return location_for_symbol(ws, &target_file, v.span, &full_path);
        }
    }

    None
}

fn location_for_symbol(ws: &Workspace, file: &str, span: Span, name: &str) -> Option<Location> {
    let source = ws.read_source(file).ok()?;
    let index = LineIndex::new(&source);
    let range = if let Some((s, e)) =
        find_ident_in_slice(&source, span.start, span.end.max(span.start), name)
    {
        index.range_for_bytes(&source, s, e)
    } else {
        index.range_for_span(&source, span)
    };
    Some(Location {
        uri: ws.uri_for_path(file),
        range,
    })
}

// ---------------------------------------------------------------------------
// PrepareRename & Cross-File Rename (`textDocument/prepareRename`, `textDocument/rename`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum RenameTarget {
    Token {
        owner_file: String,
        ns_path: Vec<String>,
        name: String,
    },
    Component {
        owner_file: String,
        name: String,
    },
    StyleMixin {
        owner_file: String,
        ns_path: Vec<String>,
        name: String,
    },
    ComponentVariant {
        owner_file: String,
        component_name: String,
        name: String,
    },
    DocVariant {
        owner_file: String,
        ns_path: Vec<String>,
        name: String,
    },
    Trigger {
        owner_file: String,
        ns_path: Vec<String>,
        name: String,
    },
}

pub fn prepare_rename(
    ws: &mut Workspace,
    doc_path: &str,
    pos: Position,
) -> Option<PrepareRenameResponse> {
    let (_, range, placeholder) = resolve_rename_target(ws, doc_path, pos)?;
    Some(PrepareRenameResponse { range, placeholder })
}

pub fn rename(
    ws: &mut Workspace,
    doc_path: &str,
    pos: Position,
    new_name: &str,
) -> Result<WorkspaceEdit, String> {
    if !is_valid_pc_ident(new_name) {
        return Err(format!("`{new_name}` is not a valid Paperclip identifier"));
    }
    let Some((target, _, _)) = resolve_rename_target(ws, doc_path, pos) else {
        return Err("No renameable Paperclip symbol at cursor".to_string());
    };

    let files = ws.discover_workspace_pc_files(doc_path);
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();

    for file in files {
        let Ok(source) = ws.read_source(&file) else {
            continue;
        };
        let Some(graph) = ws.load_graph_tolerant(&file) else {
            continue;
        };
        let Some(doc) = graph.documents.get(&file) else {
            continue;
        };
        let index = LineIndex::new(&source);
        let spans = collect_rename_byte_ranges(&graph, &file, doc, &source, &target);
        if spans.is_empty() {
            continue;
        }
        let edits: Vec<TextEdit> = spans
            .into_iter()
            .map(|(s, e)| TextEdit {
                range: index.range_for_bytes(&source, s, e),
                new_text: new_name.to_string(),
            })
            .collect();
        changes.insert(ws.uri_for_path(&file), edits);
    }

    Ok(WorkspaceEdit { changes })
}

/// Resolve the symbol under cursor into a portable [`paperclip::GraphMutationOp`] suitable for
/// `DotworkSessionService.RefactorPc`, using `to_rel_path` to convert absolute workspace paths to
/// session-relative `.pc` paths.
pub fn rename_graph_op<F>(
    ws: &mut Workspace,
    doc_path: &str,
    pos: Position,
    new_name: &str,
    mut to_rel_path: F,
) -> Result<GraphMutationOp, String>
where
    F: FnMut(&str) -> String,
{
    if !is_valid_pc_ident(new_name) {
        return Err(format!("`{new_name}` is not a valid Paperclip identifier"));
    }
    let Some((target, _, _)) = resolve_rename_target(ws, doc_path, pos) else {
        return Err("No renameable Paperclip symbol at cursor".to_string());
    };
    let op = match target {
        RenameTarget::Token {
            owner_file,
            ns_path,
            name,
        } => GraphMutationOp::RenameToken {
            file: to_rel_path(&owner_file),
            namespace_path: ns_path,
            old_name: name,
            new_name: new_name.to_string(),
        },
        RenameTarget::Component { owner_file, name } => GraphMutationOp::RenameComponent {
            file: to_rel_path(&owner_file),
            old_name: name,
            new_name: new_name.to_string(),
        },
        RenameTarget::StyleMixin {
            owner_file,
            ns_path,
            name,
        } => GraphMutationOp::RenameMixin {
            file: to_rel_path(&owner_file),
            namespace_path: ns_path,
            old_name: name,
            new_name: new_name.to_string(),
        },
        RenameTarget::ComponentVariant {
            owner_file,
            component_name,
            name,
        } => GraphMutationOp::RenameVariant {
            file: to_rel_path(&owner_file),
            component: component_name,
            old_name: name,
            new_name: new_name.to_string(),
        },
        RenameTarget::DocVariant {
            owner_file,
            ns_path,
            name,
        } => GraphMutationOp::RenameDocVariant {
            file: to_rel_path(&owner_file),
            namespace_path: ns_path,
            old_name: name,
            new_name: new_name.to_string(),
        },
        RenameTarget::Trigger {
            owner_file,
            ns_path,
            name,
        } => GraphMutationOp::RenameTrigger {
            file: to_rel_path(&owner_file),
            namespace_path: ns_path,
            old_name: name,
            new_name: new_name.to_string(),
        },
    };
    Ok(op)
}

/// Build a full-document `TextEdit` replacing `old_src` with `new_src`.
fn full_doc_replace_edit(old_src: &str, new_src: String) -> TextEdit {
    let idx = LineIndex::new(old_src);
    let end = idx.position_at(old_src, old_src.len());
    TextEdit {
        range: Range {
            start: Position {
                line: 0,
                character: 0,
            },
            end,
        },
        new_text: new_src,
    }
}

/// Compute cross-file import rewrites for `workspace/willRenameFiles` using Paperclip's unified
/// [`GraphMutationOp::RenameFile`] AST engine.
///
/// Per the LSP spec, edits to the file being renamed target `old_uri` (applied by the editor
/// immediately before moving the file on disk), while edits to importers target their own URIs.
pub fn will_rename_files_edit(
    ws: &mut Workspace,
    renames: &[(String, String)],
) -> Result<WorkspaceEdit, String> {
    let mut pc_renames: Vec<(String, String)> = Vec::new();
    for (old_path, new_path) in renames {
        let old_norm = normalize_path(old_path);
        let new_norm = normalize_path(new_path);
        if old_norm.ends_with(".pc") && new_norm.ends_with(".pc") && old_norm != new_norm {
            pc_renames.push((old_norm, new_norm));
        }
    }
    if pc_renames.is_empty() {
        return Ok(WorkspaceEdit {
            changes: BTreeMap::new(),
        });
    }

    let anchor = pc_renames[0].0.clone();
    let files = ws.discover_workspace_pc_files(&anchor);
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut docs: BTreeMap<String, std::sync::Arc<Document>> = BTreeMap::new();
    for file in files {
        let Ok(src) = ws.read_source(&file) else {
            continue;
        };
        if let Ok(doc) = parse_document(&src, &file) {
            docs.insert(file.clone(), std::sync::Arc::new(doc));
            sources.insert(file, src);
        }
    }
    if docs.is_empty() {
        return Ok(WorkspaceEdit {
            changes: BTreeMap::new(),
        });
    }

    let mut graph = PcGraph {
        entry: anchor,
        documents: docs,
        ..Default::default()
    };

    // Track current_path -> original_path so edits to a renamed file target `old_uri`.
    let mut original_for_current: BTreeMap<String, String> = BTreeMap::new();
    let mut touched_current: BTreeSet<String> = BTreeSet::new();

    for (old_norm, new_norm) in &pc_renames {
        if !graph.documents.contains_key(old_norm) {
            continue;
        }
        let op = GraphMutationOp::RenameFile {
            from_file: old_norm.clone(),
            to_file: new_norm.clone(),
        };
        let outcome = apply_graph_op(&mut graph, &op).map_err(|e| e.to_string())?;
        let orig = original_for_current
            .remove(old_norm)
            .unwrap_or_else(|| old_norm.clone());
        original_for_current.insert(new_norm.clone(), orig);
        for f in outcome.changed_files.into_iter().chain(outcome.added_files) {
            touched_current.insert(f);
        }
    }

    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    for cur_path in touched_current {
        let Some(doc) = graph.documents.get(&cur_path) else {
            continue;
        };
        let target_path = original_for_current
            .get(&cur_path)
            .cloned()
            .unwrap_or_else(|| cur_path.clone());
        let Some(old_src) = sources.get(&target_path) else {
            continue;
        };
        let new_src = serialize_document(doc);
        if new_src != *old_src {
            changes.insert(
                ws.uri_for_path(&target_path),
                vec![full_doc_replace_edit(old_src, new_src)],
            );
        }
    }

    Ok(WorkspaceEdit { changes })
}

/// Apply an arbitrary [`GraphMutationOp`] (with session-relative paths resolved against `pc_root`)
/// against the local workspace graph and return an LSP [`WorkspaceEdit`] for every changed file.
pub fn apply_graph_op_workspace_edit(
    ws: &mut Workspace,
    anchor_path: &str,
    rel_to_abs: impl Fn(&str) -> String,
    op: &GraphMutationOp,
) -> Result<WorkspaceEdit, String> {
    let files = ws.discover_workspace_pc_files(anchor_path);
    let mut abs_to_rel: BTreeMap<String, String> = BTreeMap::new();
    let mut rel_to_abs_map: BTreeMap<String, String> = BTreeMap::new();
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut docs: BTreeMap<String, std::sync::Arc<Document>> = BTreeMap::new();

    for abs in files {
        let Ok(src) = ws.read_source(&abs) else {
            continue;
        };
        // Compute relative key matching `rel_to_abs` inverse when possible.
        let rel = normalize_path(&abs);
        if let Ok(doc) = parse_document(&src, &rel) {
            abs_to_rel.insert(abs.clone(), rel.clone());
            rel_to_abs_map.insert(rel.clone(), abs.clone());
            docs.insert(rel, std::sync::Arc::new(doc));
            sources.insert(abs, src);
        }
    }

    // Re-key the graph by session-relative paths if `op.primary_file()` matches `rel_to_abs`.
    let primary_abs = normalize_path(&rel_to_abs(&op.primary_file()));
    let use_rel_keys = primary_abs != normalize_path(&op.primary_file()) && sources.contains_key(&primary_abs);

    let (mut graph, key_to_abs): (PcGraph, BTreeMap<String, String>) = if use_rel_keys {
        // Infer common prefix from `primary_abs` minus `op.primary_file()`.
        let primary_rel = normalize_path(&op.primary_file());
        let prefix = primary_abs
            .strip_suffix(&primary_rel)
            .unwrap_or("")
            .to_string();
        let mut rel_docs = BTreeMap::new();
        let mut map = BTreeMap::new();
        for (abs, src) in &sources {
            if let Some(rel) = abs.strip_prefix(&prefix) {
                let rel_clean = normalize_path(rel.trim_start_matches('/'));
                if let Ok(doc) = parse_document(src, &rel_clean) {
                    rel_docs.insert(rel_clean.clone(), std::sync::Arc::new(doc));
                    map.insert(rel_clean, abs.clone());
                }
            }
        }
        (
            PcGraph {
                entry: primary_rel,
                documents: rel_docs,
                ..Default::default()
            },
            map,
        )
    } else {
        (
            PcGraph {
                entry: normalize_path(anchor_path),
                documents: docs,
                ..Default::default()
            },
            rel_to_abs_map,
        )
    };

    let outcome = apply_graph_op(&mut graph, op).map_err(|e| e.to_string())?;
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    for changed in outcome.changed_files {
        let Some(doc) = graph.documents.get(&changed) else {
            continue;
        };
        let abs = key_to_abs
            .get(&changed)
            .cloned()
            .unwrap_or_else(|| normalize_path(&rel_to_abs(&changed)));
        let Some(old_src) = sources.get(&abs) else {
            continue;
        };
        let new_src = serialize_document(doc);
        if new_src != *old_src {
            changes.insert(
                ws.uri_for_path(&abs),
                vec![full_doc_replace_edit(old_src, new_src)],
            );
        }
    }
    Ok(WorkspaceEdit { changes })
}

fn resolve_rename_target(
    ws: &mut Workspace,
    doc_path: &str,
    pos: Position,
) -> Option<(RenameTarget, Range, String)> {
    let norm = normalize_path(doc_path);
    let open = ws.open_docs.get(&norm)?.clone();
    let offset = open.index.offset_at(&open.text, pos);
    let graph = ws.load_graph_tolerant(&norm)?;
    let doc = graph.documents.get(&norm)?;

    let (full_start, _full_end, full_path, seg_idx, seg_start, seg_end) =
        dotted_path_at(&open.text, offset)?;
    let segments: Vec<String> = full_path.split('.').map(str::to_string).collect();
    // Only rename the leaf symbol segment (not an import alias or namespace prefix).
    if seg_idx + 1 != segments.len() {
        return None;
    }
    let leaf = segments.last()?.clone();
    let seg_range = open.index.range_for_bytes(&open.text, seg_start, seg_end);
    let ref_path = RefPath {
        segments: segments.clone(),
    };

    let line_str = open.index.line_str(&open.text, pos.line as usize);
    let line_start = open.index.line_start(pos.line as usize);
    let col_in_line = full_start.saturating_sub(line_start);
    let before_on_line = &line_str[..col_in_line.min(line_str.len())];

    // 1. Local declaration at cursor?
    if let Some((ns_path, tok)) = find_local_token_with_ns_at(doc, offset) {
        if tok.name == leaf {
            return Some((
                RenameTarget::Token {
                    owner_file: norm,
                    ns_path,
                    name: tok.name.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }
    if let Some((ns_path, st)) = find_local_style_with_ns_at(doc, offset) {
        if st.name.as_deref() == Some(leaf.as_str()) {
            return Some((
                RenameTarget::StyleMixin {
                    owner_file: norm,
                    ns_path,
                    name: leaf.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }
    for comp in &doc.components {
        if comp.name == leaf && offset >= comp.span.start && offset <= comp.span.end {
            // Check if cursor is on the component header line
            if pos.line as usize + 1 == comp.span.line {
                return Some((
                    RenameTarget::Component {
                        owner_file: norm,
                        name: comp.name.clone(),
                    },
                    seg_range,
                    leaf,
                ));
            }
        }
    }
    if let Some((ns_path, dv)) = find_local_doc_variant_with_ns_at(doc, offset) {
        if dv.name == leaf {
            return Some((
                RenameTarget::DocVariant {
                    owner_file: norm,
                    ns_path,
                    name: dv.name.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }
    if let Some((ns_path, tr)) = find_local_trigger_with_ns_at(doc, offset) {
        if tr.name == leaf {
            return Some((
                RenameTarget::Trigger {
                    owner_file: norm,
                    ns_path,
                    name: tr.name.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }

    // 2. Style mixin reference (`extends ...`)
    if before_on_line.contains("extends") {
        if let Some((owner, st)) = graph.resolve_style_mixin(&norm, &ref_path) {
            let ns_path = compute_owner_ns_path(&graph, &norm, &owner, &ref_path);
            if let Some(name) = st.name.clone() {
                return Some((
                    RenameTarget::StyleMixin {
                        owner_file: owner,
                        ns_path,
                        name,
                    },
                    seg_range,
                    leaf,
                ));
            }
        }
    }

    // 3. Token reference (`var(alias.tok)` or bare `alias.tok`)
    if let Some((owner, tok)) = graph.resolve_token(&norm, &ref_path) {
        let ns_path = compute_owner_ns_path(&graph, &norm, &owner, &ref_path);
        return Some((
            RenameTarget::Token {
                owner_file: owner,
                ns_path,
                name: tok.name.clone(),
            },
            seg_range,
            leaf,
        ));
    }

    // 4. Component reference (`HeroCard`, `currents.Currents`)
    let (comp_ns, comp_name) = match segments.as_slice() {
        [single] => (None, single.as_str()),
        [ns, name] => (Some(ns.as_str()), name.as_str()),
        _ => (None, ""),
    };
    if !comp_name.is_empty() {
        if let Some((owner, comp)) = graph.resolve_component(&norm, comp_ns, comp_name) {
            return Some((
                RenameTarget::Component {
                    owner_file: owner,
                    name: comp.name.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }

    // 5. Document variant reference (`theme.light`, `light`)
    if let Some((owner, dv)) = graph.resolve_doc_variant(&norm, &ref_path) {
        let ns_path = compute_owner_ns_path(&graph, &norm, &owner, &ref_path);
        return Some((
            RenameTarget::DocVariant {
                owner_file: owner,
                ns_path,
                name: dv.name.clone(),
            },
            seg_range,
            leaf,
        ));
    }

    // 6. Trigger reference
    if let Some((owner, tr)) = graph.resolve_trigger(&norm, &ref_path) {
        let ns_path = compute_owner_ns_path(&graph, &norm, &owner, &ref_path);
        return Some((
            RenameTarget::Trigger {
                owner_file: owner,
                ns_path,
                name: tr.name.clone(),
            },
            seg_range,
            leaf,
        ));
    }

    // 7. Enclosing component's variant (declaration or `style variant <name>` / `transition`)
    if let Some(comp) = enclosing_component(doc, offset) {
        if find_component_variant(comp, &leaf).is_some() {
            return Some((
                RenameTarget::ComponentVariant {
                    owner_file: norm,
                    component_name: comp.name.clone(),
                    name: leaf.clone(),
                },
                seg_range,
                leaf,
            ));
        }
    }

    None
}

fn compute_owner_ns_path(
    graph: &PcGraph,
    from_file: &str,
    owner_file: &str,
    ref_path: &RefPath,
) -> Vec<String> {
    let segs = &ref_path.segments;
    if segs.len() <= 1 {
        return Vec::new();
    }
    if owner_file != from_file {
        // First segment was the import alias; middle segments are namespaces inside owner_file.
        if graph
            .resolve_import_doc(from_file, &segs[0])
            .is_some_and(|(f, _)| f == owner_file)
        {
            return segs[1..segs.len() - 1].to_vec();
        }
    }
    segs[..segs.len() - 1].to_vec()
}

/// Collect all sorted, deduplicated `(byte_start, byte_end)` occurrences of `target` in `file`.
fn collect_rename_byte_ranges(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    source: &str,
    target: &RenameTarget,
) -> Vec<(usize, usize)> {
    let mut hits: BTreeSet<(usize, usize)> = BTreeSet::new();

    match target {
        RenameTarget::Token {
            owner_file,
            ns_path,
            name,
        } => {
            // 1. Declaration in owner file
            if file == owner_file {
                if let Some(tok) = find_token_by_ns(doc, ns_path, name) {
                    if let Some(r) = find_ident_in_slice(
                        source,
                        tok.span.start,
                        tok.span.end.max(tok.span.start),
                        name,
                    ) {
                        hits.insert(r);
                    }
                }
            }
            // 2. All dotted/bare references in source that resolve to `(owner_file, ns_path, name)`
            for (full_start, full_end, full_text) in scan_dotted_identifiers(source) {
                if is_non_value_symbol_position(source, full_start, full_end) {
                    continue;
                }
                let rp = RefPath {
                    segments: full_text.split('.').map(str::to_string).collect(),
                };
                if rp.segments.last().map(String::as_str) != Some(name.as_str()) {
                    continue;
                }
                if let Some((res_file, res_tok)) = graph.resolve_token(file, &rp) {
                    let res_ns = compute_owner_ns_path(graph, file, &res_file, &rp);
                    if res_file == *owner_file && res_tok.name == *name && res_ns == *ns_path {
                        let leaf_start = full_end - name.len();
                        if leaf_start >= full_start {
                            hits.insert((leaf_start, full_end));
                        }
                    }
                }
            }
        }
        RenameTarget::StyleMixin {
            owner_file,
            ns_path,
            name,
        } => {
            if file == owner_file {
                if let Some(st) = find_style_by_ns(doc, ns_path, name) {
                    if let Some(r) = find_ident_in_slice(
                        source,
                        st.span.start,
                        st.span.end.max(st.span.start),
                        name,
                    ) {
                        hits.insert(r);
                    }
                }
            }
            for (full_start, full_end, full_text) in scan_dotted_identifiers(source) {
                if !is_style_mixin_extends_position(source, full_start) {
                    continue;
                }
                let rp = RefPath {
                    segments: full_text.split('.').map(str::to_string).collect(),
                };
                if rp.segments.last().map(String::as_str) != Some(name.as_str()) {
                    continue;
                }
                if let Some((res_file, res_st)) = graph.resolve_style_mixin(file, &rp) {
                    let res_ns = compute_owner_ns_path(graph, file, &res_file, &rp);
                    if res_file == *owner_file
                        && res_st.name.as_deref() == Some(name.as_str())
                        && res_ns == *ns_path
                    {
                        let leaf_start = full_end - name.len();
                        if leaf_start >= full_start {
                            hits.insert((leaf_start, full_end));
                        }
                    }
                }
            }
        }
        RenameTarget::Component { owner_file, name } => {
            // 1. Component declaration in owner file
            if file == owner_file {
                for comp in &doc.components {
                    if comp.name == *name {
                        // Restrict to header line to avoid matching occurrences inside body
                        let idx = LineIndex::new(source);
                        let (ls, le) = idx.line_byte_range(source, comp.span.line.saturating_sub(1));
                        if let Some(r) = find_ident_in_slice(source, ls, le, name) {
                            hits.insert(r);
                        }
                    }
                }
            }
            // 2. All element instantiations across components & top-level frames
            for comp in &doc.components {
                if let Some(ref render) = comp.render {
                    collect_component_instantiations(
                        graph, file, source, render, owner_file, name, &mut hits,
                    );
                }
            }
            for frame in &doc.frames {
                collect_component_instantiations(
                    graph, file, source, frame, owner_file, name, &mut hits,
                );
            }
        }
        RenameTarget::ComponentVariant {
            owner_file,
            component_name,
            name,
        } => {
            if file == owner_file {
                if let Some(comp) = doc.components.iter().find(|c| c.name == *component_name) {
                    // Variant declaration
                    for v in &comp.variants {
                        if variant_decl_has_name(v, name) {
                            if let Some(r) = find_ident_in_slice(
                                source,
                                v.span.start,
                                v.span.end.max(v.span.start),
                                name,
                            ) {
                                hits.insert(r);
                            }
                        }
                    }
                    // Transitions & blends
                    for tr in &comp.transitions {
                        if tr.from == *name || tr.to == *name {
                            for r in find_all_idents_in_slice(source, tr.span.start, tr.span.end, name) {
                                hits.insert(r);
                            }
                        }
                    }
                    for bl in &comp.blends {
                        if bl.stops.iter().any(|s| s.state == *name) {
                            for r in find_all_idents_in_slice(source, bl.span.start, bl.span.end, name) {
                                hits.insert(r);
                            }
                        }
                    }
                    // `style variant ...` blocks in render tree
                    if let Some(ref render) = comp.render {
                        collect_style_variant_refs(source, render, name, &mut hits);
                    }
                }
            }
            // Component call arguments (`HeroCard(primary: true)`) across all files
            for comp in &doc.components {
                if let Some(ref render) = comp.render {
                    collect_component_variant_call_args(
                        graph,
                        file,
                        source,
                        render,
                        owner_file,
                        component_name,
                        name,
                        &mut hits,
                    );
                }
            }
            for frame in &doc.frames {
                collect_component_variant_call_args(
                    graph,
                    file,
                    source,
                    frame,
                    owner_file,
                    component_name,
                    name,
                    &mut hits,
                );
            }
        }
        RenameTarget::DocVariant {
            owner_file,
            ns_path,
            name,
        } => {
            if file == owner_file {
                if let Some(dv) = find_doc_variant_by_ns(doc, ns_path, name) {
                    if let Some(r) = find_ident_in_slice(
                        source,
                        dv.span.start,
                        dv.span.end.max(dv.span.start),
                        name,
                    ) {
                        hits.insert(r);
                    }
                }
            }
            for (full_start, full_end, full_text) in scan_dotted_identifiers(source) {
                let rp = RefPath {
                    segments: full_text.split('.').map(str::to_string).collect(),
                };
                if rp.segments.last().map(String::as_str) != Some(name.as_str()) {
                    continue;
                }
                if let Some((res_file, res_dv)) = graph.resolve_doc_variant(file, &rp) {
                    let res_ns = compute_owner_ns_path(graph, file, &res_file, &rp);
                    if res_file == *owner_file && res_dv.name == *name && res_ns == *ns_path {
                        let leaf_start = full_end - name.len();
                        if leaf_start >= full_start {
                            hits.insert((leaf_start, full_end));
                        }
                    }
                }
            }
        }
        RenameTarget::Trigger {
            owner_file,
            ns_path,
            name,
        } => {
            if file == owner_file {
                if let Some(tr) = find_trigger_by_ns(doc, ns_path, name) {
                    if let Some(r) = find_ident_in_slice(
                        source,
                        tr.span.start,
                        tr.span.end.max(tr.span.start),
                        name,
                    ) {
                        hits.insert(r);
                    }
                }
            }
            for (full_start, full_end, full_text) in scan_dotted_identifiers(source) {
                let rp = RefPath {
                    segments: full_text.split('.').map(str::to_string).collect(),
                };
                if rp.segments.last().map(String::as_str) != Some(name.as_str()) {
                    continue;
                }
                if let Some((res_file, res_tr)) = graph.resolve_trigger(file, &rp) {
                    let res_ns = compute_owner_ns_path(graph, file, &res_file, &rp);
                    if res_file == *owner_file && res_tr.name == *name && res_ns == *ns_path {
                        let leaf_start = full_end - name.len();
                        if leaf_start >= full_start {
                            hits.insert((leaf_start, full_end));
                        }
                    }
                }
            }
        }
    }

    hits.into_iter().collect()
}

fn collect_component_instantiations(
    graph: &PcGraph,
    file: &str,
    source: &str,
    el: &ElementNode,
    target_owner: &str,
    target_name: &str,
    hits: &mut BTreeSet<(usize, usize)>,
) {
    if el.tag == target_name {
        if let Some((owner, comp)) = graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            if owner == target_owner && comp.name == target_name {
                let idx = LineIndex::new(source);
                let (ls, le) = idx.line_byte_range(source, el.span.line.saturating_sub(1));
                let search_from = el.span.start.max(ls);
                if let Some(r) = find_ident_in_slice(source, search_from, le, target_name) {
                    hits.insert(r);
                }
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_component_instantiations(
                graph,
                file,
                source,
                cel,
                target_owner,
                target_name,
                hits,
            ),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_instantiations(
                            graph,
                            file,
                            source,
                            nel,
                            target_owner,
                            target_name,
                            hits,
                        );
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_component_variant_call_args(
    graph: &PcGraph,
    file: &str,
    source: &str,
    el: &ElementNode,
    target_owner: &str,
    target_comp: &str,
    variant_name: &str,
    hits: &mut BTreeSet<(usize, usize)>,
) {
    if let Some((owner, comp)) = graph.resolve_component(file, el.namespace.as_deref(), &el.tag) {
        if owner == target_owner
            && comp.name == target_comp
            && el.args.iter().any(|(k, _)| k == variant_name)
        {
            let idx = LineIndex::new(source);
            let (ls, le) = idx.line_byte_range(source, el.span.line.saturating_sub(1));
            if let Some(r) = find_ident_in_slice(source, ls, le, variant_name) {
                hits.insert(r);
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_component_variant_call_args(
                graph,
                file,
                source,
                cel,
                target_owner,
                target_comp,
                variant_name,
                hits,
            ),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_variant_call_args(
                            graph,
                            file,
                            source,
                            nel,
                            target_owner,
                            target_comp,
                            variant_name,
                            hits,
                        );
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn collect_style_variant_refs(
    source: &str,
    el: &ElementNode,
    variant_name: &str,
    hits: &mut BTreeSet<(usize, usize)>,
) {
    let idx = LineIndex::new(source);
    for st in &el.styles {
        let has_var = st
            .variant_combos
            .iter()
            .any(|combo| combo.iter().any(|v| v == variant_name));
        if has_var {
            let (ls, le) = idx.line_byte_range(source, st.span.line.saturating_sub(1));
            for r in find_all_idents_in_slice(source, ls, le, variant_name) {
                hits.insert(r);
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_style_variant_refs(source, cel, variant_name, hits),
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    if st
                        .variant_combos
                        .iter()
                        .any(|c| c.iter().any(|v| v == variant_name))
                    {
                        let (ls, le) = idx.line_byte_range(source, st.span.line.saturating_sub(1));
                        for r in find_all_idents_in_slice(source, ls, le, variant_name) {
                            hits.insert(r);
                        }
                    }
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_style_variant_refs(source, nel, variant_name, hits);
                    }
                }
            }
        }
    }
}

/// Returns true when `[start..end]` sits in a declaration or key position rather than a token
/// value reference (e.g. CSS property key `gap: 8px`, named call arg `gap: val`, `slot gap`,
/// `prop gap`, `token gap = ...`, `import ... as gap`, or `component gap`).
fn is_non_value_symbol_position(source: &str, start: usize, end: usize) -> bool {
    let after = source[end..].trim_start_matches([' ', '\t']);
    if after.starts_with(':') {
        return true;
    }
    let line_start = source[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let prefix = source[line_start..start].trim_end();
    if let Some(prev_word) = prefix
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
    {
        if matches!(
            prev_word,
            "token" | "prop" | "slot" | "insert" | "component" | "variant" | "style" | "as" | "trigger" | "override"
        ) {
            return true;
        }
    }
    false
}

/// Returns true only when `start` sits inside a `style ... extends A, B` list on the current line.
fn is_style_mixin_extends_position(source: &str, start: usize) -> bool {
    let line_start = source[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let prefix = &source[line_start..start];
    let Some(ext_pos) = prefix.rfind("extends") else {
        return false;
    };
    let before_ext_ok = ext_pos == 0
        || !prefix[..ext_pos]
            .chars()
            .next_back()
            .is_some_and(is_ident_char);
    let after_ext = &prefix[ext_pos + "extends".len()..];
    let after_ext_ok = after_ext.chars().next().is_some_and(|c| c.is_ascii_whitespace());
    before_ext_ok && after_ext_ok && !after_ext.contains('{') && !after_ext.contains(':')
}

/// Scan all dotted identifier runs outside comments and strings.
fn scan_dotted_identifiers(source: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if (b as char).is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (is_ident_char(bytes[i] as char) || bytes[i] == b'.') {
                i += 1;
            }
            let mut end = i;
            while end > start && bytes[end - 1] == b'.' {
                end -= 1;
            }
            if end > start {
                out.push((start, end, source[start..end].to_string()));
            }
            continue;
        }
        i += 1;
    }
    out
}

fn find_all_idents_in_slice(
    text: &str,
    start: usize,
    end: usize,
    name: &str,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cur = start.min(text.len());
    let limit = end.min(text.len());
    while cur < limit {
        let Some((s, e)) = find_ident_in_slice(text, cur, limit, name) else {
            break;
        };
        out.push((s, e));
        cur = e;
    }
    out
}

// ---------------------------------------------------------------------------
// AST Lookup Helpers
// ---------------------------------------------------------------------------

fn enclosing_component(doc: &Document, offset: usize) -> Option<&ComponentDecl> {
    doc.components
        .iter()
        .find(|c| offset >= c.span.start && offset <= c.span.end.max(c.span.start + 1))
}

fn find_component_variant<'a>(comp: &'a ComponentDecl, name: &str) -> Option<&'a VariantDecl> {
    comp.variants
        .iter()
        .find(|v| variant_decl_has_name(v, name))
}

fn variant_decl_has_name(v: &VariantDecl, name: &str) -> bool {
    match &v.kind {
        VariantKind::Boolean { name: n, .. } => n == name,
        VariantKind::Exclusive { group, states, .. } => {
            group == name || states.iter().any(|s| s == name)
        }
    }
}

fn find_component_prop<'a>(
    comp: &'a ComponentDecl,
    dotted_name: &str,
) -> Option<(Option<&'a str>, &'a PropDecl)> {
    for (ns, prop) in comp.all_props() {
        let full = match ns {
            Some(n) => format!("{n}.{}", prop.name),
            None => prop.name.clone(),
        };
        if full == dotted_name || (ns.is_none() && prop.name == dotted_name) {
            return Some((ns, prop));
        }
    }
    None
}

fn find_called_component_on_line<'a>(
    graph: &'a PcGraph,
    file: &str,
    line_str: &str,
) -> Option<(String, &'a ComponentDecl)> {
    let paren = line_str.find('(')?;
    let before = line_str[..paren].trim();
    for tok in before.split_whitespace().rev() {
        if let Some((ns, name)) = tok.split_once('.') {
            if let Some(res) = graph.resolve_component(file, Some(ns), name) {
                return Some(res);
            }
        } else if let Some(res) = graph.resolve_component(file, None, tok) {
            return Some(res);
        }
    }
    None
}

fn find_local_token_at(doc: &Document, offset: usize) -> Option<&TokenDecl> {
    find_local_token_with_ns_at(doc, offset).map(|(_, t)| t)
}

fn find_local_token_with_ns_at(doc: &Document, offset: usize) -> Option<(Vec<String>, &TokenDecl)> {
    for tok in &doc.tokens {
        if offset >= tok.span.start && offset <= tok.span.end {
            return Some((Vec::new(), tok));
        }
    }
    for ns in &doc.namespaces {
        if let Some(hit) = find_ns_token_at(ns, offset, &mut vec![ns.name.clone()]) {
            return Some(hit);
        }
    }
    None
}

fn find_ns_token_at<'a>(
    ns: &'a NamespaceDecl,
    offset: usize,
    path: &mut Vec<String>,
) -> Option<(Vec<String>, &'a TokenDecl)> {
    for tok in &ns.tokens {
        if offset >= tok.span.start && offset <= tok.span.end {
            return Some((path.clone(), tok));
        }
    }
    for child in &ns.namespaces {
        path.push(child.name.clone());
        if let Some(hit) = find_ns_token_at(child, offset, path) {
            return Some(hit);
        }
        path.pop();
    }
    None
}

fn find_local_style_at(doc: &Document, offset: usize) -> Option<&StyleBlock> {
    find_local_style_with_ns_at(doc, offset).map(|(_, s)| s)
}

fn find_local_style_with_ns_at(
    doc: &Document,
    offset: usize,
) -> Option<(Vec<String>, &StyleBlock)> {
    for st in &doc.styles {
        if offset >= st.span.start && offset <= st.span.end && st.name.is_some() {
            return Some((Vec::new(), st));
        }
    }
    for ns in &doc.namespaces {
        if let Some(hit) = find_ns_style_at(ns, offset, &mut vec![ns.name.clone()]) {
            return Some(hit);
        }
    }
    None
}

fn find_ns_style_at<'a>(
    ns: &'a NamespaceDecl,
    offset: usize,
    path: &mut Vec<String>,
) -> Option<(Vec<String>, &'a StyleBlock)> {
    for st in &ns.styles {
        if offset >= st.span.start && offset <= st.span.end && st.name.is_some() {
            return Some((path.clone(), st));
        }
    }
    for child in &ns.namespaces {
        path.push(child.name.clone());
        if let Some(hit) = find_ns_style_at(child, offset, path) {
            return Some(hit);
        }
        path.pop();
    }
    None
}

fn find_local_doc_variant_with_ns_at(
    doc: &Document,
    offset: usize,
) -> Option<(Vec<String>, &paperclip::DocVariantDecl)> {
    for dv in &doc.variants {
        if offset >= dv.span.start && offset <= dv.span.end {
            return Some((Vec::new(), dv));
        }
    }
    for ns in &doc.namespaces {
        if let Some(hit) = find_ns_doc_variant_at(ns, offset, &mut vec![ns.name.clone()]) {
            return Some(hit);
        }
    }
    None
}

fn find_ns_doc_variant_at<'a>(
    ns: &'a NamespaceDecl,
    offset: usize,
    path: &mut Vec<String>,
) -> Option<(Vec<String>, &'a paperclip::DocVariantDecl)> {
    for dv in &ns.variants {
        if offset >= dv.span.start && offset <= dv.span.end {
            return Some((path.clone(), dv));
        }
    }
    for child in &ns.namespaces {
        path.push(child.name.clone());
        if let Some(hit) = find_ns_doc_variant_at(child, offset, path) {
            return Some(hit);
        }
        path.pop();
    }
    None
}

fn find_local_trigger_with_ns_at(
    doc: &Document,
    offset: usize,
) -> Option<(Vec<String>, &TriggerDecl)> {
    for tr in &doc.triggers {
        if offset >= tr.span.start && offset <= tr.span.end {
            return Some((Vec::new(), tr));
        }
    }
    for ns in &doc.namespaces {
        if let Some(hit) = find_ns_trigger_at(ns, offset, &mut vec![ns.name.clone()]) {
            return Some(hit);
        }
    }
    None
}

fn find_ns_trigger_at<'a>(
    ns: &'a NamespaceDecl,
    offset: usize,
    path: &mut Vec<String>,
) -> Option<(Vec<String>, &'a TriggerDecl)> {
    for tr in &ns.triggers {
        if offset >= tr.span.start && offset <= tr.span.end {
            return Some((path.clone(), tr));
        }
    }
    for child in &ns.namespaces {
        path.push(child.name.clone());
        if let Some(hit) = find_ns_trigger_at(child, offset, path) {
            return Some(hit);
        }
        path.pop();
    }
    None
}

fn find_token_by_ns<'a>(doc: &'a Document, ns_path: &[String], name: &str) -> Option<&'a TokenDecl> {
    if ns_path.is_empty() {
        return doc.tokens.iter().find(|t| t.name == name);
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    cur.tokens.iter().find(|t| t.name == name)
}

fn find_style_by_ns<'a>(
    doc: &'a Document,
    ns_path: &[String],
    name: &str,
) -> Option<&'a StyleBlock> {
    if ns_path.is_empty() {
        return doc.styles.iter().find(|s| s.name.as_deref() == Some(name));
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    cur.styles.iter().find(|s| s.name.as_deref() == Some(name))
}

fn find_doc_variant_by_ns<'a>(
    doc: &'a Document,
    ns_path: &[String],
    name: &str,
) -> Option<&'a paperclip::DocVariantDecl> {
    if ns_path.is_empty() {
        return doc.variants.iter().find(|v| v.name == name);
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    cur.variants.iter().find(|v| v.name == name)
}

fn find_trigger_by_ns<'a>(
    doc: &'a Document,
    ns_path: &[String],
    name: &str,
) -> Option<&'a TriggerDecl> {
    if ns_path.is_empty() {
        return doc.triggers.iter().find(|t| t.name == name);
    }
    let mut cur = doc.namespaces.iter().find(|n| n.name == ns_path[0])?;
    for seg in &ns_path[1..] {
        cur = cur.namespaces.iter().find(|n| n.name == *seg)?;
    }
    cur.triggers.iter().find(|t| t.name == name)
}

#[allow(dead_code)]
fn _expr_unused_marker(_: &Expr) {}

#[cfg(test)]
mod rename_safety_tests {
    use super::*;

    #[test]
    fn token_rename_ignores_css_property_keys_and_slot_declarations() {
        let src = "\
target html
token gap = 8px
public component Stack {
  render div root {
    style {
      display: flex
      gap: gap
    }
    slot gap
  }
}
";
        let loader = paperclip::MemoryFileLoader::default().with_file("stack.pc", src);
        let graph = PcGraph::load("stack.pc", &loader).expect("graph");
        let doc = graph.documents.get("stack.pc").expect("doc");
        let target = RenameTarget::Token {
            owner_file: "stack.pc".to_string(),
            ns_path: Vec::new(),
            name: "gap".to_string(),
        };
        let spans = collect_rename_byte_ranges(&graph, "stack.pc", doc, src, &target);
        let mut patched = src.to_string();
        for (start, end) in spans.into_iter().rev() {
            patched.replace_range(start..end, "spaceSm");
        }
        assert!(patched.contains("token spaceSm = 8px"), "declaration should rename:\n{patched}");
        assert!(patched.contains("gap: spaceSm"), "value should rename while CSS key stays `gap:`:\n{patched}");
        assert!(patched.contains("slot gap"), "slot declaration must NOT be renamed:\n{patched}");
    }
}
