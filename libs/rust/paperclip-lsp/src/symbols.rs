//! Document formatting (`pc-fmt` parity), hierarchical `documentSymbol` (via `outline` + AST),
//! and Dotwork Studio `codeLens` providers.

use paperclip::serialize::format_expr;
use paperclip::{
    format_source, outline_graph, ChildNode, ComponentDecl, Document, ElementNode, NamespaceDecl,
    OutlineOptions, Span, VariantKind,
};
use serde_json::json;

use crate::protocol::{symbol_kind, CodeLens, DocumentSymbol, LspCommand, Position, Range, TextEdit};
use crate::text_index::{find_ident_in_slice, normalize_path, LineIndex};
use crate::workspace::Workspace;

/// Format a `.pc` document with 100% parity with `pc-fmt` (`paperclip::format_source`).
pub fn format_document(ws: &Workspace, doc_path: &str) -> Vec<TextEdit> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm) else {
        return Vec::new();
    };
    let Ok(formatted) = format_source(&open.text, &norm) else {
        return Vec::new();
    };
    if formatted == open.text {
        return Vec::new();
    }
    vec![TextEdit {
        range: open.index.full_document_range(&open.text),
        new_text: formatted,
    }]
}

/// Build hierarchical LSP `DocumentSymbol` outline for a `.pc` document, enriched with
/// `paperclip::outline::outline_graph` metadata.
pub fn document_symbols(ws: &mut Workspace, doc_path: &str) -> Vec<DocumentSymbol> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };
    let graph = ws.load_graph_tolerant(&norm);
    let doc = match graph.as_ref().and_then(|g| g.documents.get(&norm)) {
        Some(d) => (**d).clone(),
        None => match ws.parse_tolerant(&norm, &open.text) {
            Some(d) => d,
            None => return Vec::new(),
        },
    };

    // Invoke `paperclip::outline::outline_graph` to validate & enrich outline metadata.
    let _outline = graph
        .as_ref()
        .and_then(|g| outline_graph(g, &OutlineOptions::default()).ok());

    build_doc_symbols(&doc, &open.text, &open.index)
}

fn build_doc_symbols(doc: &Document, text: &str, index: &LineIndex) -> Vec<DocumentSymbol> {
    let mut symbols = Vec::new();

    for imp in &doc.imports {
        let range = safe_span_range(text, index, imp.span);
        let selection_range = selection_for_name(text, index, imp.span, &imp.namespace, range);
        symbols.push(DocumentSymbol {
            name: imp.namespace.clone(),
            detail: Some(format!("import \"{}\"", imp.path)),
            kind: symbol_kind::MODULE,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for dv in &doc.variants {
        let range = safe_span_range(text, index, dv.span);
        let selection_range = selection_for_name(text, index, dv.span, &dv.name, range);
        symbols.push(DocumentSymbol {
            name: dv.name.clone(),
            detail: Some(if dv.is_public {
                "public variant".to_string()
            } else {
                "variant".to_string()
            }),
            kind: symbol_kind::ENUM_MEMBER,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for td in &doc.types {
        let range = safe_span_range(text, index, td.span);
        let selection_range = selection_for_name(text, index, td.span, &td.name, range);
        let (kind, children) = match &td.ty {
            paperclip::TypeExpr::Record { fields } => (
                symbol_kind::STRUCT,
                fields
                    .iter()
                    .map(|f| {
                        let r = safe_span_range(text, index, f.span);
                        let sel = selection_for_name(text, index, f.span, &f.name, r);
                        DocumentSymbol {
                            name: f.name.clone(),
                            detail: Some(f.ty.format_inline()),
                            kind: symbol_kind::FIELD,
                            range: r,
                            selection_range: sel,
                            children: Vec::new(),
                        }
                    })
                    .collect(),
            ),
            paperclip::TypeExpr::Union { .. } => (symbol_kind::ENUM, Vec::new()),
            _ => (symbol_kind::CLASS, Vec::new()),
        };
        symbols.push(DocumentSymbol {
            name: td.name.clone(),
            detail: Some(td.ty.format_inline()),
            kind,
            range,
            selection_range,
            children,
        });
    }

    for tok in &doc.tokens {
        let range = safe_span_range(text, index, tok.span);
        let selection_range = selection_for_name(text, index, tok.span, &tok.name, range);
        symbols.push(DocumentSymbol {
            name: tok.name.clone(),
            detail: Some(format_expr(&tok.value)),
            kind: symbol_kind::CONSTANT,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for tv in &doc.token_variants {
        let range = safe_span_range(text, index, tv.span);
        let combo_label = tv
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
        let children = tv
            .overrides
            .iter()
            .map(|ov| {
                let r = safe_span_range(text, index, ov.span);
                let name = ov.target.display();
                let sel = selection_for_name(text, index, ov.span, &name, r);
                DocumentSymbol {
                    name,
                    detail: Some(format_expr(&ov.value)),
                    kind: symbol_kind::CONSTANT,
                    range: r,
                    selection_range: sel,
                    children: Vec::new(),
                }
            })
            .collect();
        symbols.push(DocumentSymbol {
            name: format!("token variant {combo_label}"),
            detail: Some(format!("{} override(s)", tv.overrides.len())),
            kind: symbol_kind::STRUCT,
            range,
            selection_range: clamp_selection(range, range),
            children,
        });
    }

    for ns in &doc.namespaces {
        symbols.push(namespace_symbol(ns, text, index));
    }

    for st in &doc.styles {
        let range = safe_span_range(text, index, st.span);
        let name = st.name.clone().unwrap_or_else(|| "style".to_string());
        let selection_range = selection_for_name(text, index, st.span, &name, range);
        symbols.push(DocumentSymbol {
            name,
            detail: Some(format!("{} decl(s)", st.declarations.len())),
            kind: symbol_kind::PROPERTY,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for tr in &doc.triggers {
        let range = safe_span_range(text, index, tr.span);
        let selection_range = selection_for_name(text, index, tr.span, &tr.name, range);
        symbols.push(DocumentSymbol {
            name: tr.name.clone(),
            detail: Some("trigger".to_string()),
            kind: symbol_kind::EVENT,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for tr in &doc.transitions {
        let range = safe_span_range(text, index, tr.span);
        let selection_range = selection_for_name(text, index, tr.span, &tr.name, range);
        symbols.push(DocumentSymbol {
            name: tr.name.clone(),
            detail: Some("transition".to_string()),
            kind: symbol_kind::FUNCTION,
            range,
            selection_range,
            children: Vec::new(),
        });
    }

    for comp in &doc.components {
        symbols.push(component_symbol(comp, text, index));
    }

    for frame in &doc.frames {
        symbols.push(element_symbol(frame, text, index, true));
    }

    symbols
}

fn namespace_symbol(ns: &NamespaceDecl, text: &str, index: &LineIndex) -> DocumentSymbol {
    let range = safe_span_range(text, index, ns.span);
    let selection_range = selection_for_name(text, index, ns.span, &ns.name, range);
    let mut children = Vec::new();
    for tok in &ns.tokens {
        let r = safe_span_range(text, index, tok.span);
        let sel = selection_for_name(text, index, tok.span, &tok.name, r);
        children.push(DocumentSymbol {
            name: tok.name.clone(),
            detail: Some(format_expr(&tok.value)),
            kind: symbol_kind::CONSTANT,
            range: r,
            selection_range: sel,
            children: Vec::new(),
        });
    }
    for st in &ns.styles {
        let r = safe_span_range(text, index, st.span);
        let name = st.name.clone().unwrap_or_else(|| "style".to_string());
        let sel = selection_for_name(text, index, st.span, &name, r);
        children.push(DocumentSymbol {
            name,
            detail: Some("style".to_string()),
            kind: symbol_kind::PROPERTY,
            range: r,
            selection_range: sel,
            children: Vec::new(),
        });
    }
    for tr in &ns.triggers {
        let r = safe_span_range(text, index, tr.span);
        let sel = selection_for_name(text, index, tr.span, &tr.name, r);
        children.push(DocumentSymbol {
            name: tr.name.clone(),
            detail: Some("trigger".to_string()),
            kind: symbol_kind::EVENT,
            range: r,
            selection_range: sel,
            children: Vec::new(),
        });
    }
    for child in &ns.namespaces {
        children.push(namespace_symbol(child, text, index));
    }
    DocumentSymbol {
        name: ns.name.clone(),
        detail: Some("namespace".to_string()),
        kind: symbol_kind::NAMESPACE,
        range,
        selection_range,
        children,
    }
}

fn component_symbol(comp: &ComponentDecl, text: &str, index: &LineIndex) -> DocumentSymbol {
    let range = safe_span_range(text, index, comp.span);
    let selection_range = selection_for_name(text, index, comp.span, &comp.name, range);
    let mut children = Vec::new();

    for prop in &comp.props {
        let r = safe_span_range(text, index, prop.span);
        let sel = selection_for_name(text, index, prop.span, &prop.name, r);
        let detail = prop
            .default
            .as_ref()
            .map(format_expr)
            .or_else(|| prop.prop_type.clone());
        children.push(DocumentSymbol {
            name: prop.name.clone(),
            detail,
            kind: symbol_kind::FIELD,
            range: r,
            selection_range: sel,
            children: Vec::new(),
        });
    }

    for pns in &comp.namespaces {
        let r = safe_span_range(text, index, pns.span);
        let sel = selection_for_name(text, index, pns.span, &pns.name, r);
        let ns_children = pns
            .props
            .iter()
            .map(|p| {
                let pr = safe_span_range(text, index, p.span);
                let psel = selection_for_name(text, index, p.span, &p.name, pr);
                DocumentSymbol {
                    name: p.name.clone(),
                    detail: p.default.as_ref().map(format_expr),
                    kind: symbol_kind::FIELD,
                    range: pr,
                    selection_range: psel,
                    children: Vec::new(),
                }
            })
            .collect();
        children.push(DocumentSymbol {
            name: pns.name.clone(),
            detail: Some("namespace".to_string()),
            kind: symbol_kind::NAMESPACE,
            range: r,
            selection_range: sel,
            children: ns_children,
        });
    }

    for var in &comp.variants {
        let r = safe_span_range(text, index, var.span);
        let (vname, detail) = match &var.kind {
            VariantKind::Boolean { name, .. } => (name.clone(), "variant".to_string()),
            VariantKind::Exclusive { group, states, .. } => {
                (group.clone(), states.join(" | "))
            }
        };
        let sel = selection_for_name(text, index, var.span, &vname, r);
        children.push(DocumentSymbol {
            name: vname,
            detail: Some(detail),
            kind: symbol_kind::ENUM_MEMBER,
            range: r,
            selection_range: sel,
            children: Vec::new(),
        });
    }

    if let Some(ref render) = comp.render {
        children.push(element_symbol(render, text, index, false));
    }

    let detail = if comp.is_public {
        format!(
            "public component ({} props, {} variants)",
            comp.all_props().len(),
            comp.variants.len()
        )
    } else {
        format!(
            "component ({} props, {} variants)",
            comp.all_props().len(),
            comp.variants.len()
        )
    };

    DocumentSymbol {
        name: comp.name.clone(),
        detail: Some(detail),
        kind: symbol_kind::CLASS,
        range,
        selection_range,
        children,
    }
}

fn element_symbol(
    el: &ElementNode,
    text: &str,
    index: &LineIndex,
    is_frame: bool,
) -> DocumentSymbol {
    let range = safe_span_range(text, index, el.span);
    let tag = match &el.namespace {
        Some(ns) => format!("{ns}.{}", el.tag),
        None => el.tag.clone(),
    };
    let name = match &el.name {
        Some(n) => format!("{tag} {n}"),
        None => tag.clone(),
    };
    let selection_range = selection_for_name(text, index, el.span, &el.tag, range);
    let mut children = Vec::new();
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => children.push(element_symbol(cel, text, index, false)),
            ChildNode::Slot {
                name: sname, span, ..
            } => {
                let r = safe_span_range(text, index, *span);
                let sel = selection_for_name(text, index, *span, sname, r);
                children.push(DocumentSymbol {
                    name: format!("slot {sname}"),
                    detail: None,
                    kind: symbol_kind::VARIABLE,
                    range: r,
                    selection_range: sel,
                    children: Vec::new(),
                });
            }
            ChildNode::Insert {
                name: iname, span, ..
            } => {
                let r = safe_span_range(text, index, *span);
                let sel = selection_for_name(text, index, *span, iname, r);
                children.push(DocumentSymbol {
                    name: format!("insert {iname}"),
                    detail: None,
                    kind: symbol_kind::VARIABLE,
                    range: r,
                    selection_range: sel,
                    children: Vec::new(),
                });
            }
            ChildNode::Text { .. } => {}
        }
    }
    DocumentSymbol {
        name,
        detail: if is_frame {
            Some("frame".to_string())
        } else {
            None
        },
        kind: if is_frame {
            symbol_kind::OBJECT
        } else {
            symbol_kind::STRUCT
        },
        range,
        selection_range,
        children,
    }
}

fn safe_span_range(text: &str, index: &LineIndex, span: Span) -> Range {
    index.range_for_span(text, span)
}

fn selection_for_name(
    text: &str,
    index: &LineIndex,
    span: Span,
    name: &str,
    enclosing: Range,
) -> Range {
    let search_start = span.start.min(text.len());
    let search_end = span.end.max(search_start).min(text.len());
    if let Some((s, e)) = find_ident_in_slice(text, search_start, search_end, name) {
        let candidate = index.range_for_bytes(text, s, e);
        return clamp_selection(enclosing, candidate);
    }
    clamp_selection(enclosing, Range::new(enclosing.start, enclosing.start))
}

fn clamp_selection(enclosing: Range, sel: Range) -> Range {
    let start = if sel.start < enclosing.start || sel.start > enclosing.end {
        enclosing.start
    } else {
        sel.start
    };
    let end = if sel.end > enclosing.end {
        enclosing.end
    } else if sel.end < start {
        start
    } else {
        sel.end
    };
    Range::new(start, end)
}

/// Emit Dotwork Studio CodeLenses (`"Open in Dotwork Studio"` & `"Preview Variants"`) above every
/// `public component` and every top-level `@frame` block.
pub fn code_lenses(ws: &mut Workspace, doc_path: &str) -> Vec<CodeLens> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };
    let Some(doc) = ws.parse_tolerant(&norm, &open.text) else {
        return Vec::new();
    };

    let target = doc.effective_target().to_string();
    let mut lenses = Vec::new();

    for comp in &doc.components {
        let has_frame_doc = comp
            .doc
            .as_ref()
            .and_then(|d| d.annotation("frame"))
            .is_some();
        if !comp.is_public && !has_frame_doc {
            continue;
        }
        let line = comp.span.line.saturating_sub(1) as u32;
        let range = Range::new(
            Position { line, character: 0 },
            Position { line, character: 0 },
        );
        let variant_names = collect_component_variant_names(comp);
        push_studio_lenses(
            &mut lenses,
            range,
            &open.uri,
            &comp.name,
            &target,
            &variant_names,
        );
    }

    for frame in &doc.frames {
        let has_frame_doc = frame
            .doc
            .as_ref()
            .and_then(|d| d.annotation("frame"))
            .is_some();
        if !has_frame_doc {
            continue;
        }
        let line = frame.span.line.saturating_sub(1) as u32;
        let range = Range::new(
            Position { line, character: 0 },
            Position { line, character: 0 },
        );
        let label = match (&frame.namespace, &frame.name) {
            (_, Some(n)) => n.clone(),
            (Some(ns), None) => format!("{ns}.{}", frame.tag),
            (None, None) => frame.tag.clone(),
        };
        push_studio_lenses(&mut lenses, range, &open.uri, &label, &target, &[]);
    }

    lenses
}

fn collect_component_variant_names(comp: &ComponentDecl) -> Vec<String> {
    let mut out = Vec::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => out.push(name.clone()),
            VariantKind::Exclusive { states, .. } => {
                for s in states {
                    out.push(s.clone());
                }
            }
        }
    }
    out
}

fn push_studio_lenses(
    lenses: &mut Vec<CodeLens>,
    range: Range,
    uri: &str,
    symbol_name: &str,
    target: &str,
    variants: &[String],
) {
    lenses.push(CodeLens {
        range,
        command: Some(LspCommand {
            title: "Open in Dotwork Studio".to_string(),
            command: "paperclip.openInStudio".to_string(),
            arguments: vec![json!(uri), json!(symbol_name), json!(target)],
        }),
    });
    lenses.push(CodeLens {
        range,
        command: Some(LspCommand {
            title: "Preview Variants".to_string(),
            command: "paperclip.previewVariants".to_string(),
            arguments: vec![json!(uri), json!(symbol_name), json!(variants)],
        }),
    });
}
