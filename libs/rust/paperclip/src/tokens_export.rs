//! Pure, zero-I/O multi-format design token exporter (`paperclip::tokens_export`, issue #17).
//!
//! Exports public tokens (including nested `namespace`s) from any [`PcGraph`] into:
//! - W3C Design Tokens Community Group JSON (`json` / `dtcg`)
//! - CSS Custom Properties (`css`)
//! - SCSS Variables (`scss`)
//! - TypeScript const object + union type (`ts`)
//! - Swift 6 `DesignTokens` enum (`swift`)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::ast::{Document, Expr, NamespaceDecl, TokenDecl};
use crate::semantic::PcGraph;
use crate::serialize::{format_expr, format_number, quote_str};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenExportFormat {
    DtcgJson,
    Css,
    Scss,
    TypeScript,
    Swift,
}

impl TokenExportFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "json" | "dtcg" | "dtcg-json" => Some(Self::DtcgJson),
            "css" => Some(Self::Css),
            "scss" | "sass" => Some(Self::Scss),
            "ts" | "typescript" | "js" => Some(Self::TypeScript),
            "swift" => Some(Self::Swift),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    Color,
    Dimension,
    Number,
    String,
    Other,
}

impl TokenKind {
    pub fn dtcg_type(self) -> &'static str {
        match self {
            TokenKind::Color => "color",
            TokenKind::Dimension => "dimension",
            TokenKind::Number => "number",
            TokenKind::String => "string",
            TokenKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedToken {
    /// Hierarchical path segments (e.g. `["space05"]` or `["cyan", "ink"]`).
    pub path: Vec<String>,
    /// Hyphenated canonical name (`space05`, `cyan-ink`).
    pub css_name: String,
    pub kind: TokenKind,
    pub value: Expr,
    pub css_value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    pub file: String,
}

fn classify_expr(expr: &Expr) -> TokenKind {
    match expr {
        Expr::HexColor(_) => TokenKind::Color,
        Expr::FunctionCall { name, .. }
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "rgb" | "rgba" | "hsl" | "hsla" | "oklch" | "oklab" | "color-mix"
            ) =>
        {
            TokenKind::Color
        }
        Expr::Measurement { .. } => TokenKind::Dimension,
        Expr::Number(_) => TokenKind::Number,
        Expr::Str(_) => TokenKind::String,
        _ => TokenKind::Other,
    }
}

fn resolve_expr_aliases(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    depth: usize,
) -> Expr {
    if depth >= 16 {
        return expr.clone();
    }
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((owner_file, tok)) = graph.resolve_token(file, path) {
                resolve_expr_aliases(graph, &owner_file, &tok.value, depth + 1)
            } else {
                expr.clone()
            }
        }
        Expr::Keyword(name) => {
            let path = crate::ast::RefPath {
                segments: vec![name.clone()],
            };
            if let Some((owner_file, tok)) = graph.resolve_token(file, &path) {
                resolve_expr_aliases(graph, &owner_file, &tok.value, depth + 1)
            } else {
                expr.clone()
            }
        }
        other => other.clone(),
    }
}

fn push_token(
    graph: &PcGraph,
    file: &str,
    prefix: &[String],
    tok: &TokenDecl,
    out: &mut Vec<ResolvedToken>,
    seen: &mut BTreeSet<String>,
) {
    let mut path = prefix.to_vec();
    path.push(tok.name.clone());
    let css_name = path.join("-");
    if !seen.insert(css_name.clone()) {
        return;
    }
    let resolved = resolve_expr_aliases(graph, file, &tok.value, 0);
    let kind = classify_expr(&resolved);
    let css_value = format_expr(&resolved);
    let doc = tok
        .doc
        .as_ref()
        .map(|d| d.text.trim().to_string())
        .filter(|s| !s.is_empty());
    out.push(ResolvedToken {
        path,
        css_name,
        kind,
        value: resolved,
        css_value,
        doc,
        file: file.to_string(),
    });
}

fn collect_ns(
    graph: &PcGraph,
    file: &str,
    ns: &NamespaceDecl,
    prefix: &[String],
    out: &mut Vec<ResolvedToken>,
    seen: &mut BTreeSet<String>,
) {
    let mut next_prefix = prefix.to_vec();
    next_prefix.push(ns.name.clone());
    for tok in &ns.tokens {
        if tok.is_public || ns.is_public {
            push_token(graph, file, &next_prefix, tok, out, seen);
        }
    }
    for child in &ns.namespaces {
        if child.is_public || ns.is_public {
            collect_ns(graph, file, child, &next_prefix, out, seen);
        }
    }
}

fn collect_doc_tokens(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    prefix: &[String],
    out: &mut Vec<ResolvedToken>,
    seen: &mut BTreeSet<String>,
) {
    for tok in &doc.tokens {
        if tok.is_public {
            push_token(graph, file, prefix, tok, out, seen);
        }
    }
    for ns in &doc.namespaces {
        if ns.is_public {
            collect_ns(graph, file, ns, prefix, out, seen);
        }
    }
}

/// Collect all public tokens reachable from `graph.entry` (local public tokens + public namespaces,
/// plus imported public tokens under their import alias if the entry file itself declares none).
pub fn collect_exported_tokens(graph: &PcGraph) -> Result<Vec<ResolvedToken>, String> {
    let entry_doc = graph.entry_doc()?;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    collect_doc_tokens(graph, &graph.entry, entry_doc, &[], &mut out, &mut seen);
    if out.is_empty() {
        for imp in &entry_doc.imports {
            if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(&graph.entry, &imp.namespace) {
                collect_doc_tokens(
                    graph,
                    &imp_file,
                    imp_doc,
                    std::slice::from_ref(&imp.namespace),
                    &mut out,
                    &mut seen,
                );
            }
        }
    }
    Ok(out)
}

/// Export all resolved public tokens in `graph` to the requested [`TokenExportFormat`].
pub fn export_tokens(graph: &PcGraph, format: TokenExportFormat) -> Result<String, String> {
    let tokens = collect_exported_tokens(graph)?;
    Ok(format_exported_tokens(&tokens, format))
}

pub fn format_exported_tokens(tokens: &[ResolvedToken], format: TokenExportFormat) -> String {
    match format {
        TokenExportFormat::DtcgJson => emit_dtcg_json(tokens),
        TokenExportFormat::Css => emit_css(tokens),
        TokenExportFormat::Scss => emit_scss(tokens),
        TokenExportFormat::TypeScript => emit_typescript(tokens),
        TokenExportFormat::Swift => emit_swift(tokens),
    }
}

fn insert_dtcg_node(root: &mut Map<String, Value>, path: &[String], leaf: Value) {
    if path.is_empty() {
        return;
    }
    if path.len() == 1 {
        root.insert(path[0].clone(), leaf);
        return;
    }
    let entry = root
        .entry(path[0].clone())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(ref mut obj) = entry {
        insert_dtcg_node(obj, &path[1..], leaf);
    }
}

fn emit_dtcg_json(tokens: &[ResolvedToken]) -> String {
    let mut root = Map::new();
    for tok in tokens {
        let mut leaf = Map::new();
        leaf.insert("$type".to_string(), json!(tok.kind.dtcg_type()));
        let val = match &tok.value {
            Expr::Number(n) => json!(n),
            Expr::Str(s) => json!(s),
            _ => json!(tok.css_value),
        };
        leaf.insert("$value".to_string(), val);
        if let Some(ref desc) = tok.doc {
            leaf.insert("$description".to_string(), json!(desc));
        }
        insert_dtcg_node(&mut root, &tok.path, Value::Object(leaf));
    }
    let mut s = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".to_string());
    s.push('\n');
    s
}

fn emit_css(tokens: &[ResolvedToken]) -> String {
    let mut out = String::from("/* Generated by paperclip tokens export */\n:root {\n");
    for tok in tokens {
        if let Some(ref desc) = tok.doc {
            let one_line = desc.lines().next().unwrap_or("").trim();
            if !one_line.is_empty() {
                out.push_str(&format!("  /* {one_line} */\n"));
            }
        }
        out.push_str(&format!("  --{}: {};\n", tok.css_name, tok.css_value));
    }
    out.push_str("}\n");
    out
}

fn emit_scss(tokens: &[ResolvedToken]) -> String {
    let mut out = String::from("// Generated by paperclip tokens export\n");
    for tok in tokens {
        if let Some(ref desc) = tok.doc {
            let one_line = desc.lines().next().unwrap_or("").trim();
            if !one_line.is_empty() {
                out.push_str(&format!("// {one_line}\n"));
            }
        }
        out.push_str(&format!("${}: {} !default;\n", tok.css_name, tok.css_value));
    }
    out
}

fn to_camel_ident(segments: &[String]) -> String {
    let mut out = String::new();
    for (i, seg) in segments.iter().enumerate() {
        for (j, part) in seg.split(['-', '_']).filter(|s| !s.is_empty()).enumerate() {
            if i == 0 && j == 0 {
                out.push_str(part);
            } else {
                let mut chars = part.chars();
                if let Some(first) = chars.next() {
                    out.push(first.to_ascii_uppercase());
                    out.push_str(chars.as_str());
                }
            }
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("_{out}")
    } else {
        out
    }
}

fn emit_typescript(tokens: &[ResolvedToken]) -> String {
    let mut out = String::from("// Generated by paperclip tokens export\nexport const tokens = {\n");
    for tok in tokens {
        let key = to_camel_ident(&tok.path);
        let val = match &tok.value {
            Expr::Number(n) => format_number(*n),
            Expr::Str(s) => quote_str(s),
            _ => quote_str(&tok.css_value),
        };
        out.push_str(&format!("  {key}: {val},\n"));
    }
    out.push_str("} as const;\n\nexport type TokenName = keyof typeof tokens;\n");
    out
}

fn swift_type_and_literal(tok: &ResolvedToken) -> (&'static str, String) {
    match &tok.value {
        Expr::Measurement { value, unit } if unit == "px" => ("CGFloat", format_number(*value)),
        Expr::Number(n) => ("Double", format_number(*n)),
        Expr::Str(s) => ("String", quote_str(s)),
        _ => ("String", quote_str(&tok.css_value)),
    }
}

fn emit_swift(tokens: &[ResolvedToken]) -> String {
    let mut out = String::from(
        "// Generated by paperclip tokens export\nimport CoreGraphics\n\npublic enum DesignTokens {\n",
    );
    let mut root_tokens: Vec<&ResolvedToken> = Vec::new();
    let mut grouped: BTreeMap<String, Vec<&ResolvedToken>> = BTreeMap::new();

    for tok in tokens {
        if tok.path.len() == 1 {
            root_tokens.push(tok);
        } else {
            grouped
                .entry(tok.path[0].clone())
                .or_default()
                .push(tok);
        }
    }

    for tok in root_tokens {
        let ident = to_camel_ident(&tok.path);
        let (ty, lit) = swift_type_and_literal(tok);
        out.push_str(&format!("  public static let {ident}: {ty} = {lit}\n"));
    }
    for (ns, items) in grouped {
        let mut chars = ns.chars();
        let ns_type = match chars.next() {
            Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
            None => "Group".to_string(),
        };
        out.push_str(&format!("\n  public enum {ns_type} {{\n"));
        for tok in items {
            let ident = to_camel_ident(&tok.path[1..]);
            let (ty, lit) = swift_type_and_literal(tok);
            out.push_str(&format!("    public static let {ident}: {ty} = {lit}\n"));
        }
        out.push_str("  }\n");
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    #[test]
    fn exports_tokens_and_namespaces_to_dtcg_css_scss_ts_and_swift() {
        let src = r#"
/** Surface background */
public token surface = #121216
/** IBM Carbon space05 */
public token space05 = 16px
public token aliasGap = space05

public namespace cyan {
  token ink = #a3d5ea
}
"#;
        let loader = MemoryFileLoader::default().with_file("tokens.pc", src);
        let graph = PcGraph::load("tokens.pc", &loader).expect("load");

        let dtcg = export_tokens(&graph, TokenExportFormat::DtcgJson).expect("dtcg");
        let parsed: Value = serde_json::from_str(&dtcg).expect("valid json");
        assert_eq!(parsed["surface"]["$type"], json!("color"));
        assert_eq!(parsed["surface"]["$value"], json!("#121216"));
        assert_eq!(parsed["space05"]["$type"], json!("dimension"));
        assert_eq!(parsed["space05"]["$value"], json!("16px"));
        assert_eq!(parsed["aliasGap"]["$value"], json!("16px"));
        assert_eq!(parsed["cyan"]["ink"]["$value"], json!("#a3d5ea"));

        let css = export_tokens(&graph, TokenExportFormat::Css).expect("css");
        assert!(css.contains("--surface: #121216;"));
        assert!(css.contains("--space05: 16px;"));
        assert!(css.contains("--cyan-ink: #a3d5ea;"));

        let scss = export_tokens(&graph, TokenExportFormat::Scss).expect("scss");
        assert!(scss.contains("$space05: 16px !default;"));
        assert!(scss.contains("$cyan-ink: #a3d5ea !default;"));

        let ts = export_tokens(&graph, TokenExportFormat::TypeScript).expect("ts");
        assert!(ts.contains("space05: \"16px\","));
        assert!(ts.contains("cyanInk: \"#a3d5ea\","));

        let swift = export_tokens(&graph, TokenExportFormat::Swift).expect("swift");
        assert!(swift.contains("public static let space05: CGFloat = 16"));
        assert!(swift.contains("public enum Cyan {"));
        assert!(swift.contains("public static let ink: String = \"#a3d5ea\""));
    }
}
