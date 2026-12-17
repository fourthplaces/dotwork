//! Deterministic `.pc` serializer (`Document` -> clean formatted Paperclip source).
//!
//! Used for AST mutation write-back, round-trip testing, and `.pc` export from Dotwork sessions.

use std::collections::HashMap;

use crate::ast::*;

type AllowMap<'a> = HashMap<&'a str, Vec<&'a LintAllowDirective>>;

fn build_allow_map(doc: &Document) -> AllowMap<'_> {
    let mut map: AllowMap<'_> = HashMap::new();
    for allow in &doc.lint_allows {
        if let Some(ref tid) = allow.target_id {
            map.entry(tid.as_str()).or_default().push(allow);
        }
    }
    map
}

fn write_allows(out: &mut String, allows: &AllowMap<'_>, id: &str, level: usize) {
    if let Some(list) = allows.get(id) {
        for allow in list {
            indent(out, level);
            out.push_str(&allow.format_comment());
            out.push('\n');
        }
    }
}

pub fn serialize_document(doc: &Document) -> String {
    let allows = build_allow_map(doc);
    let mut out = String::new();

    if let Some(ref target) = doc.target {
        out.push_str(&format!("target {target}\n"));
        if !doc.imports.is_empty()
            || !doc.types.is_empty()
            || !doc.variants.is_empty()
            || !doc.tokens.is_empty()
            || !doc.fonts.is_empty()
            || !doc.token_variants.is_empty()
            || !doc.styles.is_empty()
            || !doc.triggers.is_empty()
            || !doc.components.is_empty()
            || !doc.frames.is_empty()
            || !doc.namespaces.is_empty()
        {
            out.push('\n');
        }
    }

    for imp in &doc.imports {
        write_allows(&mut out, &allows, &imp.id, 0);
        out.push_str(&format!(
            "import {} as {}\n",
            quote_str(&imp.path),
            imp.namespace
        ));
    }
    if !doc.imports.is_empty() {
        out.push('\n');
    }

    for td in &doc.types {
        write_allows(&mut out, &allows, &td.id, 0);
        write_type_decl(&mut out, td, 0);
    }
    if !doc.types.is_empty() {
        out.push('\n');
    }

    for dv in &doc.variants {
        write_doc_variant(&mut out, dv, 0);
    }
    if !doc.variants.is_empty() {
        out.push('\n');
    }

    for tok in &doc.tokens {
        write_allows(&mut out, &allows, &tok.id, 0);
        write_doc(&mut out, tok.doc.as_ref(), 0);
        if tok.is_public {
            out.push_str("public ");
        }
        if let Some(ref ty) = tok.type_expr {
            out.push_str(&format!(
                "token {}: {} = {}\n",
                tok.name,
                ty.format_inline(),
                format_expr(&tok.value)
            ));
        } else {
            out.push_str(&format!("token {} = {}\n", tok.name, format_expr(&tok.value)));
        }
    }
    if !doc.tokens.is_empty() {
        out.push('\n');
    }

    for font in &doc.fonts {
        write_allows(&mut out, &allows, &font.id, 0);
        write_font(&mut out, font, 0);
        out.push('\n');
    }

    for tv in &doc.token_variants {
        write_token_variant_block(&mut out, tv, 0);
        out.push('\n');
    }

    for ns in &doc.namespaces {
        write_namespace(&mut out, ns, &allows, 0);
        out.push('\n');
    }

    for style in &doc.styles {
        write_style(&mut out, style, &allows, 0);
        out.push('\n');
    }

    for trig in &doc.triggers {
        write_allows(&mut out, &allows, &trig.id, 0);
        write_trigger(&mut out, trig, 0);
        out.push('\n');
    }

    for tr in &doc.transitions {
        write_allows(&mut out, &allows, &tr.id, 0);
        write_named_transition(&mut out, tr, 0);
        out.push('\n');
    }

    for comp in &doc.components {
        write_allows(&mut out, &allows, &comp.id, 0);
        write_doc(&mut out, comp.doc.as_ref(), 0);
        if comp.is_public {
            out.push_str("public ");
        }
        if let Some(ref impl_ref) = comp.implements {
            out.push_str(&format!(
                "component {} implements {} {{\n",
                comp.name,
                impl_ref.display()
            ));
        } else {
            out.push_str(&format!("component {} {{\n", comp.name));
        }

        for sc in &comp.scripts {
            indent(&mut out, 1);
            out.push_str(&format!(
                "script({})\n",
                sc.args
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", format_expr(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !comp.scripts.is_empty() {
            out.push('\n');
        }

        for prop in &comp.props {
            write_prop(&mut out, prop, 1);
        }

        for ns in &comp.namespaces {
            if !comp.props.is_empty() {
                out.push('\n');
            }
            indent(&mut out, 1);
            out.push_str(&format!("namespace {} {{\n", ns.name));
            for prop in &ns.props {
                write_prop(&mut out, prop, 2);
            }
            indent(&mut out, 1);
            out.push_str("}\n");
        }

        if (!comp.props.is_empty() || !comp.namespaces.is_empty())
            && (!comp.variants.is_empty()
                || !comp.transitions.is_empty()
                || !comp.blends.is_empty()
                || comp.render.is_some())
        {
            out.push('\n');
        }

        for variant in &comp.variants {
            indent(&mut out, 1);
            match &variant.kind {
                VariantKind::Boolean { name, triggers } => {
                    out.push_str(&format!("variant {name}"));
                    write_inline_triggers(&mut out, triggers);
                }
                VariantKind::Exclusive {
                    group,
                    states,
                    initial,
                    triggers,
                } => {
                    if states.first().map(String::as_str) == Some(initial.as_str()) {
                        out.push_str(&format!("variant {group} = {}", states.join(" | ")));
                    } else {
                        out.push_str(&format!(
                            "variant {group} = {} default {initial}",
                            states.join(" | ")
                        ));
                    }
                    write_inline_triggers(&mut out, triggers);
                }
            }
            out.push('\n');
        }

        for sig in &comp.signals {
            write_doc(&mut out, sig.doc.as_ref(), 1);
            indent(&mut out, 1);
            if sig.params.is_empty() {
                out.push_str(&format!("signal {}\n", sig.name));
            } else {
                let ps: Vec<String> = sig
                    .params
                    .iter()
                    .map(|p| {
                        let ty = p
                            .type_expr
                            .as_ref()
                            .map(TypeExpr::format_inline)
                            .unwrap_or_else(|| p.param_type.clone());
                        format!("{}: {ty}", p.name)
                    })
                    .collect();
                out.push_str(&format!("signal {}({})\n", sig.name, ps.join(", ")));
            }
        }

        for tr in &comp.transitions {
            indent(&mut out, 1);
            let arrow = if tr.bidirectional { "<->" } else { "->" };
            out.push_str(&format!("transition {} {arrow} {}", tr.from, tr.to));
            if let Some(ref on) = tr.on_trigger {
                out.push_str(&format!(" on {on}"));
            }
            if let Some(ref ext) = tr.extends {
                out.push_str(&format!(" extends {}", ext.display()));
            }
            if !tr.stops.is_empty() {
                out.push_str(" {\n");
                for d in &tr.props {
                    indent(&mut out, 2);
                    out.push_str(&format!("{}: {}\n", d.name, format_expr(&d.value)));
                }
                for stop in &tr.stops {
                    indent(&mut out, 2);
                    if let Some(ref easing) = stop.easing {
                        out.push_str(&format!(
                            "{} -> {} with {}\n",
                            format_expr(&stop.at),
                            stop.state,
                            format_expr(easing)
                        ));
                    } else {
                        out.push_str(&format!("{} -> {}\n", format_expr(&stop.at), stop.state));
                    }
                }
                indent(&mut out, 1);
                out.push('}');
            } else if !tr.props.is_empty() {
                out.push_str(" { ");
                out.push_str(
                    &tr.props
                        .iter()
                        .map(|d| format!("{}: {}", d.name, format_expr(&d.value)))
                        .collect::<Vec<_>>()
                        .join("; "),
                );
                out.push_str(" }");
            }
            out.push('\n');
        }

        for blend in &comp.blends {
            indent(&mut out, 1);
            if let Some(ref bname) = blend.name {
                out.push_str(&format!("blend {} {bname} {{\n", blend.driver));
            } else {
                out.push_str(&format!("blend {} {{\n", blend.driver));
            }
            for d in &blend.props {
                indent(&mut out, 2);
                out.push_str(&format!("{}: {}\n", d.name, format_expr(&d.value)));
            }
            for stop in &blend.stops {
                indent(&mut out, 2);
                if let Some(ref easing) = stop.easing {
                    out.push_str(&format!(
                        "{} -> {} with {}\n",
                        format_expr(&stop.at),
                        stop.state,
                        format_expr(easing)
                    ));
                } else {
                    out.push_str(&format!("{} -> {}\n", format_expr(&stop.at), stop.state));
                }
            }
            indent(&mut out, 1);
            out.push_str("}\n");
        }

        if let Some(ref render) = comp.render {
            if !comp.variants.is_empty()
                || !comp.signals.is_empty()
                || !comp.transitions.is_empty()
                || !comp.blends.is_empty()
            {
                out.push('\n');
            }
            write_allows(&mut out, &allows, &render.id, 1);
            write_doc(&mut out, render.doc.as_ref(), 1);
            indent(&mut out, 1);
            out.push_str("render ");
            write_element_inline(&mut out, render, &allows, 1);
            out.push('\n');
        }

        out.push_str("}\n\n");
    }

    for frame in &doc.frames {
        write_allows(&mut out, &allows, &frame.id, 0);
        write_doc(&mut out, frame.doc.as_ref(), 0);
        write_element_inline(&mut out, frame, &allows, 0);
        out.push_str("\n\n");
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Parse and canonically format a Paperclip `.pc` source string (`paperclip fmt`).
///
/// Guaranteed idempotent: `format_source(&format_source(src, p)?, p)? == format_source(src, p)?`.
pub fn format_source(source: &str, file_path: &str) -> Result<String, String> {
    let doc = crate::parser::parse_document(source, file_path)
        .map_err(|e| format!("{file_path}: {e}"))?;
    Ok(serialize_document(&doc))
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_doc(out: &mut String, doc: Option<&DocComment>, level: usize) {
    let Some(doc) = doc else {
        return;
    };
    if doc.text.is_empty() && doc.annotations.is_empty() {
        return;
    }
    indent(out, level);
    out.push_str("/**\n");
    for line in doc.text.lines() {
        indent(out, level);
        out.push_str(" * ");
        out.push_str(line);
        out.push('\n');
    }
    for ann in &doc.annotations {
        indent(out, level);
        out.push_str(" * @");
        out.push_str(&ann.name);
        if !ann.args.is_empty() {
            out.push('(');
            out.push_str(
                &ann.args
                    .iter()
                    .map(format_call_arg)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            out.push(')');
        }
        out.push('\n');
    }
    indent(out, level);
    out.push_str(" */\n");
}

fn write_inline_triggers(out: &mut String, triggers: &[Vec<TriggerAtom>]) {
    if triggers.is_empty() {
        return;
    }
    out.push_str(" trigger { ");
    out.push_str(
        &triggers
            .iter()
            .map(|c| {
                c.iter()
                    .map(format_trigger_atom)
                    .collect::<Vec<_>>()
                    .join(" + ")
            })
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str(" }");
}

fn format_trigger_atom(atom: &TriggerAtom) -> String {
    match atom {
        TriggerAtom::Str(s) => quote_str(s),
        TriggerAtom::Reference(r) => r.display(),
        TriggerAtom::Bool(b) => b.to_string(),
        TriggerAtom::Call { name, args } => format!(
            "{name}({})",
            args.iter()
                .map(format_call_arg)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TriggerAtom::Compare { left, op, right } => {
            format!("{} {op} {}", left.display(), format_expr(right))
        }
    }
}

fn write_trigger(out: &mut String, trig: &TriggerDecl, level: usize) {
    indent(out, level);
    if trig.is_public {
        out.push_str("public ");
    }
    out.push_str(&format!("trigger {} {{\n", trig.name));
    for combo in &trig.combos {
        indent(out, level + 1);
        out.push_str(
            &combo
                .iter()
                .map(format_trigger_atom)
                .collect::<Vec<_>>()
                .join(" + "),
        );
        out.push('\n');
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_named_transition(out: &mut String, tr: &NamedTransitionDecl, level: usize) {
    write_doc(out, tr.doc.as_ref(), level);
    indent(out, level);
    if tr.is_public {
        out.push_str("public ");
    }
    out.push_str(&format!("transition {} {{\n", tr.name));
    for prop in &tr.props {
        indent(out, level + 1);
        out.push_str(&format!("{}: {}\n", prop.name, format_expr(&prop.value)));
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_doc_variant(out: &mut String, dv: &DocVariantDecl, level: usize) {
    write_doc(out, dv.doc.as_ref(), level);
    indent(out, level);
    if dv.is_public {
        out.push_str("public ");
    }
    out.push_str(&format!("variant {}", dv.name));
    write_inline_triggers(out, &dv.triggers);
    out.push('\n');
}

fn write_token_variant_block(out: &mut String, tv: &TokenVariantBlock, level: usize) {
    indent(out, level);
    out.push_str("token variant ");
    out.push_str(
        &tv.variant_combos
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(RefPath::display)
                    .collect::<Vec<_>>()
                    .join(" + ")
            })
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str(" {\n");
    for ov in &tv.overrides {
        indent(out, level + 1);
        out.push_str(&format!("{}: {}\n", ov.target.display(), format_expr(&ov.value)));
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_type_decl(out: &mut String, td: &TypeDecl, level: usize) {
    write_doc(out, td.doc.as_ref(), level);
    indent(out, level);
    if td.is_public {
        out.push_str("public ");
    }
    out.push_str(&format!("type {} = ", td.name));
    match &td.ty {
        TypeExpr::Record { fields } if !fields.is_empty() => {
            out.push_str("{\n");
            for field in fields {
                write_doc(out, field.doc.as_ref(), level + 1);
                indent(out, level + 1);
                let opt = if field.optional { "?" } else { "" };
                out.push_str(&format!("{}{}: {}", field.name, opt, field.ty.format_inline()));
                if !field.constraints.is_empty() {
                    out.push_str(" where { ");
                    out.push_str(
                        &field
                            .constraints
                            .iter()
                            .map(|d| format!("{}: {}", d.name, format_expr(&d.value)))
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                    out.push_str(" }");
                }
                out.push('\n');
            }
            indent(out, level);
            out.push_str("}\n");
        }
        TypeExpr::Union { variants }
            if variants
                .iter()
                .any(|v| matches!(v, TypeExpr::Record { .. })) =>
        {
            out.push('\n');
            for variant in variants {
                indent(out, level + 1);
                out.push_str("| ");
                out.push_str(&variant.format_inline());
                out.push('\n');
            }
        }
        other => {
            out.push_str(&other.format_inline());
            out.push('\n');
        }
    }
}

fn write_namespace(out: &mut String, ns: &NamespaceDecl, allows: &AllowMap<'_>, level: usize) {
    write_allows(out, allows, &ns.id, level);
    indent(out, level);
    if ns.is_public {
        out.push_str("public ");
    }
    out.push_str(&format!("namespace {} {{\n", ns.name));
    for td in &ns.types {
        write_type_decl(out, td, level + 1);
    }
    for dv in &ns.variants {
        write_doc_variant(out, dv, level + 1);
    }
    for tok in &ns.tokens {
        write_allows(out, allows, &tok.id, level + 1);
        write_doc(out, tok.doc.as_ref(), level + 1);
        indent(out, level + 1);
        if let Some(ref ty) = tok.type_expr {
            out.push_str(&format!(
                "token {}: {} = {}\n",
                tok.name,
                ty.format_inline(),
                format_expr(&tok.value)
            ));
        } else {
            out.push_str(&format!("token {} = {}\n", tok.name, format_expr(&tok.value)));
        }
    }
    for font in &ns.fonts {
        write_font(out, font, level + 1);
    }
    for tv in &ns.token_variants {
        write_token_variant_block(out, tv, level + 1);
    }
    for style in &ns.styles {
        write_style(out, style, allows, level + 1);
    }
    for trig in &ns.triggers {
        write_trigger(out, trig, level + 1);
    }
    for tr in &ns.transitions {
        write_named_transition(out, tr, level + 1);
    }
    for child in &ns.namespaces {
        write_namespace(out, child, allows, level + 1);
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_prop(out: &mut String, prop: &PropDecl, level: usize) {
    write_doc(out, prop.doc.as_ref(), level);
    indent(out, level);
    let opt = if prop.optional { "?" } else { "" };
    out.push_str(&format!("prop {}{}", prop.name, opt));
    if let Some(ref te) = prop.type_expr {
        out.push_str(&format!(": {}", te.format_inline()));
    } else if let Some(ref ty) = prop.prop_type {
        out.push_str(&format!(": {ty}"));
    }
    if let Some(ref def) = prop.default {
        out.push_str(&format!(" = {}", format_expr(def)));
    }
    if !prop.constraints.is_empty() {
        out.push_str(" where { ");
        out.push_str(
            &prop
                .constraints
                .iter()
                .map(|d| format!("{}: {}", d.name, format_expr(&d.value)))
                .collect::<Vec<_>>()
                .join(", "),
        );
        out.push_str(" }");
    }
    out.push('\n');
}

fn is_simple_font_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn write_font(out: &mut String, font: &FontDecl, level: usize) {
    write_doc(out, font.doc.as_ref(), level);
    indent(out, level);
    if font.is_public {
        out.push_str("public ");
    }
    let name = if is_simple_font_ident(&font.name) {
        font.name.clone()
    } else {
        quote_str(&font.name)
    };
    out.push_str(&format!("font {name} {{\n"));
    for prop in &font.props {
        indent(out, level + 1);
        out.push_str(&format!("{}: {}\n", prop.name, format_expr(&prop.value)));
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_style(out: &mut String, style: &StyleBlock, allows: &AllowMap<'_>, level: usize) {
    write_allows(out, allows, &style.id, level);
    indent(out, level);
    if style.is_public {
        out.push_str("public ");
    }
    out.push_str("style");
    if let Some(ref name) = style.name {
        out.push(' ');
        out.push_str(name);
    }
    if !style.variant_combos.is_empty() {
        out.push_str(" variant ");
        out.push_str(
            &style
                .variant_combos
                .iter()
                .map(|and_group| and_group.join(" + "))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if let Some(ref pseudo) = style.pseudo {
        out.push(' ');
        out.push_str(&quote_str(pseudo));
    }
    if let Some(ref gt) = style.global_target {
        out.push_str(" global ");
        out.push_str(&quote_str(gt));
    }
    if !style.extends.is_empty() {
        out.push_str(" extends ");
        out.push_str(
            &style
                .extends
                .iter()
                .map(RefPath::display)
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if style.declarations.is_empty() && style.nested_styles.is_empty() {
        if style.extends.is_empty() {
            out.push_str(" {}\n");
        } else {
            out.push('\n');
        }
        return;
    }
    out.push_str(" {\n");
    for decl in &style.declarations {
        write_allows(out, allows, &decl.id, level + 1);
        indent(out, level + 1);
        out.push_str(&format!("{}: {}\n", decl.name, format_expr(&decl.value)));
    }
    for nested in &style.nested_styles {
        write_style(out, nested, allows, level + 1);
    }
    indent(out, level);
    out.push_str("}\n");
}

fn write_element_inline(out: &mut String, el: &ElementNode, allows: &AllowMap<'_>, level: usize) {
    if let Some(ref ns) = el.namespace {
        out.push_str(ns);
        out.push('.');
        out.push_str(&el.tag);
    } else if crate::parser::RESERVED_CHILD_KEYWORDS.contains(&el.tag.as_str()) {
        out.push('`');
        out.push_str(&el.tag);
        out.push('`');
    } else {
        out.push_str(&el.tag);
    }
    if let Some(ref name) = el.name {
        out.push(' ');
        out.push_str(name);
    }
    if let Some(ref ext) = el.extends {
        out.push_str(" extends ");
        out.push_str(ext);
    }
    if !el.args.is_empty() {
        out.push('(');
        out.push_str(
            &el.args
                .iter()
                .map(|(k, v)| format!("{k}: {}", format_expr(v)))
                .collect::<Vec<_>>()
                .join(", "),
        );
        out.push(')');
    }
    if el.styles.is_empty()
        && el.signals.is_empty()
        && el.overrides.is_empty()
        && el.children.is_empty()
    {
        return;
    }
    out.push_str(" {\n");
    for style in &el.styles {
        write_style(out, style, allows, level + 1);
    }
    for sig in &el.signals {
        indent(out, level + 1);
        out.push_str(&format!("on {} -> {}\n", sig.event, sig.target));
    }
    for ov in &el.overrides {
        write_allows(out, allows, &ov.id, level + 1);
        indent(out, level + 1);
        out.push_str(&format!("override {} {{\n", ov.path.join(".")));
        for v in &ov.variants {
            indent(out, level + 2);
            out.push_str(&format!("variant {v}\n"));
        }
        if let Some(ref txt) = ov.text {
            indent(out, level + 2);
            out.push_str(&format!("text {}\n", format_expr(txt)));
        }
        for (k, v) in &ov.attrs {
            indent(out, level + 2);
            out.push_str(&format!("{k}: {}\n", format_expr(v)));
        }
        for style in &ov.styles {
            write_style(out, style, allows, level + 2);
        }
        indent(out, level + 1);
        out.push_str("}\n");
    }
    for child in &el.children {
        write_child(out, child, allows, level + 1);
    }
    indent(out, level);
    out.push('}');
}

fn write_child(out: &mut String, child: &ChildNode, allows: &AllowMap<'_>, level: usize) {
    match child {
        ChildNode::Element(el) => {
            write_allows(out, allows, &el.id, level);
            write_doc(out, el.doc.as_ref(), level);
            indent(out, level);
            write_element_inline(out, el, allows, level);
            out.push('\n');
        }
        ChildNode::Text {
            name,
            value,
            styles,
            ..
        } => {
            indent(out, level);
            out.push_str(&format!("text {}", format_expr(value)));
            if let Some(ref n) = name {
                out.push_str(" as ");
                out.push_str(n);
            }
            if !styles.is_empty() {
                out.push_str(" {\n");
                for style in styles {
                    write_style(out, style, allows, level + 1);
                }
                indent(out, level);
                out.push('}');
            }
            out.push('\n');
        }
        ChildNode::Slot {
            name,
            styles,
            children,
            ..
        } => {
            indent(out, level);
            out.push_str(&format!("slot {name}"));
            if !styles.is_empty() || !children.is_empty() {
                out.push_str(" {\n");
                for st in styles {
                    write_style(out, st, allows, level + 1);
                }
                for c in children {
                    write_child(out, c, allows, level + 1);
                }
                indent(out, level);
                out.push('}');
            }
            out.push('\n');
        }
        ChildNode::Insert { name, children, .. } => {
            indent(out, level);
            out.push_str(&format!("insert {name} {{\n"));
            for c in children {
                write_child(out, c, allows, level + 1);
            }
            indent(out, level);
            out.push_str("}\n");
        }
    }
}

pub fn format_call_arg(arg: &CallArg) -> String {
    match &arg.name {
        Some(n) => format!("{n}: {}", format_expr(&arg.value)),
        None => format_expr(&arg.value),
    }
}

pub fn format_expr(expr: &Expr) -> String {
    match expr {
        Expr::Number(n) => format_number(*n),
        Expr::Measurement { value, unit } => format!("{}{unit}", format_number(*value)),
        Expr::HexColor(h) => h.clone(),
        Expr::Bool(b) => b.to_string(),
        Expr::Str(s) => quote_str(s),
        Expr::Keyword(k) => k.clone(),
        Expr::Reference(r) => r.display(),
        Expr::Var(r) => format!("var({})", r.display()),
        Expr::FunctionCall { name, args } => format!(
            "{name}({})",
            args.iter()
                .map(format_call_arg)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::List(items) => format!(
            "[{}]",
            items.iter().map(format_expr).collect::<Vec<_>>().join(", ")
        ),
        Expr::Map(entries) => format!(
            "{{ {} }}",
            entries
                .iter()
                .map(|(k, v)| {
                    let is_bare_key = !k.is_empty()
                        && k.chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        && k.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    if is_bare_key {
                        format!("{k}: {}", format_expr(v))
                    } else {
                        format!("{}: {}", quote_str(k), format_expr(v))
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::Spaced(items) => items.iter().map(format_expr).collect::<Vec<_>>().join(" "),
        Expr::Comma(items) => items
            .iter()
            .map(format_expr)
            .collect::<Vec<_>>()
            .join(", "),
        Expr::Raw(s) => s.clone(),
        Expr::Range { min, max } => format!("{}..{}", format_expr(min), format_expr(max)),
    }
}

pub fn format_number(n: f64) -> String {
    if n.abs() < 1e-6 {
        "0".to_string()
    } else if n.fract() == 0.0 && n.abs() < 1e12 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n:.6}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed.is_empty() || trimmed == "-0" {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

pub fn quote_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
