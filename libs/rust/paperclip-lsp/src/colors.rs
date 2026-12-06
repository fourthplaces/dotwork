//! Inline color swatches (`textDocument/documentColor` & `textDocument/colorPresentation`)
//! for hex literals, `rgb`/`rgba(...)` expressions, resolved `var(alias.colorToken)` references,
//! and modern bare `alias.colorToken` references.

use paperclip::{Expr, PcGraph, RefPath};

use crate::protocol::{ColorInformation, ColorPresentation, LspColor, Range, TextEdit};
use crate::text_index::{is_ident_char, is_ident_start, normalize_path, LineIndex};
use crate::workspace::Workspace;

/// Compute all inline color swatches for the document at `doc_path`.
pub fn document_colors(ws: &mut Workspace, doc_path: &str) -> Vec<ColorInformation> {
    let norm = normalize_path(doc_path);
    let Some(open) = ws.open_docs.get(&norm).cloned() else {
        return Vec::new();
    };
    let graph = ws.load_graph_tolerant(&norm);
    scan_colors_in_source(&open.text, &open.index, &norm, graph.as_ref())
}

/// Produce editable color presentations (hex, rgba, plus matching visible tokens).
pub fn color_presentations(
    ws: &mut Workspace,
    doc_path: &str,
    color: LspColor,
    range: Range,
) -> Vec<ColorPresentation> {
    let r = (color.red.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (color.green.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (color.blue.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = color.alpha.clamp(0.0, 1.0);
    let a_byte = (a * 255.0).round() as u8;

    let hex = if a_byte == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a_byte:02x}")
    };

    let mut out = vec![ColorPresentation {
        label: hex.clone(),
        text_edit: Some(TextEdit {
            range,
            new_text: hex,
        }),
    }];

    let rgba = if a_byte == 255 {
        format!("rgb({r}, {g}, {b})")
    } else {
        let a_str = format_alpha(a);
        format!("rgba({r}, {g}, {b}, {a_str})")
    };
    out.push(ColorPresentation {
        label: rgba.clone(),
        text_edit: Some(TextEdit {
            range,
            new_text: rgba,
        }),
    });

    // Offer exact-matching visible design tokens as presentations if present in the graph.
    let norm = normalize_path(doc_path);
    if let Some(graph) = ws.load_graph_tolerant(&norm) {
        if let Some(doc) = graph.documents.get(&norm) {
            let mut matching_tokens = Vec::new();
            for tok in &doc.tokens {
                if expr_matches_rgb(&graph, &norm, &tok.value, r, g, b, a_byte) {
                    matching_tokens.push(format!("var({})", tok.name));
                }
            }
            for imp in &doc.imports {
                if let Some((imp_file, imp_doc)) =
                    graph.resolve_import_doc(&norm, &imp.namespace)
                {
                    for tok in &imp_doc.tokens {
                        if tok.is_public
                            && expr_matches_rgb(&graph, &imp_file, &tok.value, r, g, b, a_byte)
                        {
                            matching_tokens
                                .push(format!("var({}.{})", imp.namespace, tok.name));
                        }
                    }
                }
            }
            for label in matching_tokens.into_iter().take(4) {
                out.push(ColorPresentation {
                    label: label.clone(),
                    text_edit: Some(TextEdit {
                        range,
                        new_text: label,
                    }),
                });
            }
        }
    }

    out
}

fn expr_matches_rgb(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    r: u8,
    g: u8,
    b: u8,
    a_byte: u8,
) -> bool {
    let resolved = graph.resolve_expr(file, expr);
    let Some(c) = expr_to_color(&resolved) else {
        return false;
    };
    let cr = (c.red.clamp(0.0, 1.0) * 255.0).round() as u8;
    let cg = (c.green.clamp(0.0, 1.0) * 255.0).round() as u8;
    let cb = (c.blue.clamp(0.0, 1.0) * 255.0).round() as u8;
    let ca = (c.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    cr == r && cg == g && cb == b && ca == a_byte
}

fn format_alpha(a: f64) -> String {
    let s = format!("{a:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Convert a resolved Paperclip [`Expr`] into an [`LspColor`] if it represents a hex or rgb/rgba color.
pub fn expr_to_color(expr: &Expr) -> Option<LspColor> {
    match expr {
        Expr::HexColor(h) => parse_hex_color(h),
        Expr::Str(s) | Expr::Raw(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('#') {
                parse_hex_color(trimmed)
            } else {
                parse_rgb_func_str(trimmed)
            }
        }
        Expr::FunctionCall { name, args }
            if name.eq_ignore_ascii_case("rgb") || name.eq_ignore_ascii_case("rgba") =>
        {
            if args.len() < 3 {
                return None;
            }
            let r = args[0].value.as_f64()? / 255.0;
            let g = args[1].value.as_f64()? / 255.0;
            let b = args[2].value.as_f64()? / 255.0;
            let a = args
                .get(3)
                .and_then(|arg| arg.value.as_f64())
                .unwrap_or(1.0);
            Some(LspColor {
                red: r.clamp(0.0, 1.0),
                green: g.clamp(0.0, 1.0),
                blue: b.clamp(0.0, 1.0),
                alpha: a.clamp(0.0, 1.0),
            })
        }
        _ => None,
    }
}

pub fn parse_hex_color(raw: &str) -> Option<LspColor> {
    let hex = raw.strip_prefix('#')?;
    let bytes = hex.as_bytes();
    if !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let hex_digit = |b: u8| -> u8 {
        match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => 0,
        }
    };
    let pair = |hi: u8, lo: u8| -> f64 { ((hex_digit(hi) << 4) | hex_digit(lo)) as f64 / 255.0 };
    let single = |d: u8| -> f64 {
        let v = hex_digit(d);
        ((v << 4) | v) as f64 / 255.0
    };

    match bytes.len() {
        3 => Some(LspColor {
            red: single(bytes[0]),
            green: single(bytes[1]),
            blue: single(bytes[2]),
            alpha: 1.0,
        }),
        4 => Some(LspColor {
            red: single(bytes[0]),
            green: single(bytes[1]),
            blue: single(bytes[2]),
            alpha: single(bytes[3]),
        }),
        6 => Some(LspColor {
            red: pair(bytes[0], bytes[1]),
            green: pair(bytes[2], bytes[3]),
            blue: pair(bytes[4], bytes[5]),
            alpha: 1.0,
        }),
        8 => Some(LspColor {
            red: pair(bytes[0], bytes[1]),
            green: pair(bytes[2], bytes[3]),
            blue: pair(bytes[4], bytes[5]),
            alpha: pair(bytes[6], bytes[7]),
        }),
        _ => None,
    }
}

fn parse_rgb_func_str(s: &str) -> Option<LspColor> {
    let lower = s.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<f64> = inner
        .split([',', '/'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;
    if parts.len() < 3 {
        return None;
    }
    Some(LspColor {
        red: (parts[0] / 255.0).clamp(0.0, 1.0),
        green: (parts[1] / 255.0).clamp(0.0, 1.0),
        blue: (parts[2] / 255.0).clamp(0.0, 1.0),
        alpha: parts.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0),
    })
}

/// Lex-aware source scanner extracting exact ranges for hex literals, `rgb`/`rgba(...)`,
/// `var(alias.token)`, and bare `alias.token` color references while skipping comments and strings.
fn scan_colors_in_source(
    text: &str,
    index: &LineIndex,
    file_path: &str,
    graph: Option<&PcGraph>,
) -> Vec<ColorInformation> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        // Skip line comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip block comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip string literals
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        // 1. Hex color literal: `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`
        if b == b'#' {
            let start = i;
            i += 1;
            while i < len && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let slice = &text[start..i];
            let next_is_ident = i < len && is_ident_char(bytes[i] as char);
            if !next_is_ident {
                if let Some(color) = parse_hex_color(slice) {
                    out.push(ColorInformation {
                        range: index.range_for_bytes(text, start, i),
                        color,
                    });
                }
            }
            continue;
        }

        // 2. Identifiers: `var(...)`, `rgb(...)`, `rgba(...)`, or bare `alias.token`
        if is_ident_start(b as char) {
            let start = i;
            while i < len && (is_ident_char(bytes[i] as char) || bytes[i] == b'.') {
                i += 1;
            }
            let ident = &text[start..i];

            // `var(alias.tok)`
            if ident == "var" && i < len && bytes[i] == b'(' {
                let mut close = i + 1;
                while close < len && bytes[close] != b')' && bytes[close] != b'\n' {
                    close += 1;
                }
                if close < len && bytes[close] == b')' {
                    let inner = text[i + 1..close].trim();
                    if let Some(g) = graph {
                        let ref_path = RefPath {
                            segments: inner.split('.').map(str::to_string).collect(),
                        };
                        if let Some((tok_file, tok)) = g.resolve_token(file_path, &ref_path) {
                            let resolved = g.resolve_expr(&tok_file, &tok.value);
                            if let Some(color) = expr_to_color(&resolved) {
                                out.push(ColorInformation {
                                    range: index.range_for_bytes(text, start, close + 1),
                                    color,
                                });
                            }
                        }
                    }
                    i = close + 1;
                    continue;
                }
            }

            // `rgb(...)` / `rgba(...)`
            if (ident.eq_ignore_ascii_case("rgb") || ident.eq_ignore_ascii_case("rgba"))
                && i < len
                && bytes[i] == b'('
            {
                let mut close = i + 1;
                while close < len && bytes[close] != b')' && bytes[close] != b'\n' {
                    close += 1;
                }
                if close < len && bytes[close] == b')' {
                    let full = &text[start..=close];
                    if let Some(color) = parse_rgb_func_str(full) {
                        out.push(ColorInformation {
                            range: index.range_for_bytes(text, start, close + 1),
                            color,
                        });
                    }
                    i = close + 1;
                    continue;
                }
            }

            // Bare dotted token ref like `theme.faint` or `midnight.hot2`
            if ident.contains('.') && !ident.starts_with('.') && !ident.ends_with('.') {
                if let Some(g) = graph {
                    let ref_path = RefPath {
                        segments: ident.split('.').map(str::to_string).collect(),
                    };
                    if let Some((tok_file, tok)) = g.resolve_token(file_path, &ref_path) {
                        let resolved = g.resolve_expr(&tok_file, &tok.value);
                        if let Some(color) = expr_to_color(&resolved) {
                            out.push(ColorInformation {
                                range: index.range_for_bytes(text, start, i),
                                color,
                            });
                        }
                    }
                }
            }
            continue;
        }

        i += 1;
    }

    out
}
