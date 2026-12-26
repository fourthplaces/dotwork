//! Canonical per-token declaration identity (`file` + `declaredName`) extracted directly from
//! a parsed [`paperclip::PcGraph`] so Studio FieldLock paths address the exact declaring `.pc`
//! file and authored token segments (without import-alias prefixes).

use std::collections::BTreeMap;

fn collect_ns_token_origins(
    decl_file: &str,
    ns: &paperclip::ast::NamespaceDecl,
    ref_prefix: &str,
    declared_prefix: &str,
    require_public: bool,
    out: &mut BTreeMap<String, (String, String)>,
) {
    for tok in &ns.tokens {
        if !require_public || tok.is_public {
            out.insert(
                format!("{ref_prefix}.{}", tok.name),
                (decl_file.to_string(), format!("{declared_prefix}.{}", tok.name)),
            );
        }
    }
    for child in &ns.namespaces {
        if !require_public || child.is_public {
            collect_ns_token_origins(
                decl_file,
                child,
                &format!("{ref_prefix}.{}", child.name),
                &format!("{declared_prefix}.{}", child.name),
                require_public,
                out,
            );
        }
    }
}

fn collect_visible_token_origins(
    graph: &paperclip::PcGraph,
    from_file: &str,
) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let Some(doc) = graph.documents.get(from_file) else {
        return out;
    };
    for tok in &doc.tokens {
        out.insert(tok.name.clone(), (from_file.to_string(), tok.name.clone()));
    }
    for ns in &doc.namespaces {
        collect_ns_token_origins(from_file, ns, &ns.name, &ns.name, false, &mut out);
    }
    for imp in &doc.imports {
        if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(from_file, &imp.namespace) {
            for tok in &imp_doc.tokens {
                if tok.is_public {
                    out.insert(
                        format!("{}.{}", imp.namespace, tok.name),
                        (imp_file.clone(), tok.name.clone()),
                    );
                }
            }
            for ns in &imp_doc.namespaces {
                if ns.is_public {
                    collect_ns_token_origins(
                        &imp_file,
                        ns,
                        &format!("{}.{}", imp.namespace, ns.name),
                        &ns.name,
                        true,
                        &mut out,
                    );
                }
            }
        }
    }
    out
}

pub(super) fn enrich_interface_json_with_token_origins(
    graph: &paperclip::PcGraph,
    iface: &paperclip::GraphInterface,
) -> Result<serde_json::Value, String> {
    let token_origins = collect_visible_token_origins(graph, &graph.entry);
    let mut val = serde_json::to_value(iface)
        .map_err(|e| format!("Failed to serialize GraphInterface: {e}"))?;
    if let Some(tokens_arr) = val.get_mut("tokens").and_then(|v| v.as_array_mut()) {
        for item in tokens_arr {
            let key = item
                .get("refPath")
                .and_then(|v| v.as_str())
                .or_else(|| item.get("name").and_then(|v| v.as_str()))
                .map(str::to_string);
            if let (Some(k), Some(obj)) = (key, item.as_object_mut()) {
                if let Some((decl_file, declared_name)) = token_origins.get(&k) {
                    obj.insert(
                        "file".to_string(),
                        serde_json::Value::String(decl_file.clone()),
                    );
                    obj.insert(
                        "declaredName".to_string(),
                        serde_json::Value::String(declared_name.clone()),
                    );
                }
            }
        }
    }
    Ok(val)
}
