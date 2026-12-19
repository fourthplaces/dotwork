//! Pure, target-agnostic scanning and rewriting helpers for `var(...)` references embedded
//! inside [`Expr::Raw`] values (e.g. `calc(var(t.a) + var(t.b))`, `clamp(..., var(t.a))`).
//!
//! Shared across `paperclip` (graph validation, unused-import tracking, token rename/usage
//! refactoring) and output targets like `paperclip-html` so every pass sees the exact same
//! `var(...)` references with zero duplicated lexing logic.

use crate::ast::RefPath;

/// Find the byte index of the closing `)` matching the `(` at `open_paren_idx`,
/// respecting quoted string literals (`"..."`, `'...'`) and block comments (`/* ... */`).
pub fn find_matching_paren(s: &str, open_paren_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(open_paren_idx) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open_paren_idx;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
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
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Split an argument list on the first top-level `,` (depth 0 outside nested parens and strings).
pub fn split_top_level_comma(s: &str) -> (&str, Option<&str>) {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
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
        if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth = depth.saturating_sub(1);
        } else if b == b',' && depth == 0 {
            return (&s[..i], Some(&s[i + 1..]));
        }
        i += 1;
    }
    (s, None)
}

/// Parse a raw `var(...)` first argument (e.g. `t.spacing04` or `spacing04`) into a Paperclip
/// [`RefPath`]. Returns `None` for `--custom-prop` identifiers or invalid path syntax.
pub fn parse_raw_ref_path(target: &str) -> Option<RefPath> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.starts_with("--") {
        return None;
    }
    let mut segments = Vec::new();
    for seg in trimmed.split('.') {
        let s = seg.trim();
        if s.is_empty()
            || !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return None;
        }
        segments.push(s.to_string());
    }
    if segments.is_empty() {
        None
    } else {
        Some(RefPath { segments })
    }
}

/// Visit every `var(<target>[, <fallback>])` target embedded inside `raw` (including inside
/// nested fallbacks), skipping quoted strings and `/* ... */` comments.
pub fn visit_raw_var_refs(raw: &str, visit: &mut impl FnMut(&str)) {
    visit_raw_var_refs_inner(raw, 0, visit);
}

fn visit_raw_var_refs_inner(raw: &str, depth: usize, visit: &mut impl FnMut(&str)) {
    if depth > 12 || (!raw.contains("var(") && !raw.contains("VAR(") && !raw.contains("Var(")) {
        return;
    }
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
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
        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'-');
        if !prev_is_ident && i + 4 <= bytes.len() && raw[i..i + 4].eq_ignore_ascii_case("var(") {
            if let Some(close_idx) = find_matching_paren(raw, i + 3) {
                let inner = &raw[i + 4..close_idx];
                let (target_raw, fallback_raw) = split_top_level_comma(inner);
                let target = target_raw.trim();
                if !target.is_empty() {
                    visit(target);
                }
                if let Some(fb) = fallback_raw {
                    visit_raw_var_refs_inner(fb, depth + 1, visit);
                }
                i = close_idx + 1;
                continue;
            }
        }
        i += 1;
    }
}

/// Recursively rewrite every `var(<target>[, <fallback>])` call embedded inside `raw`
/// (skipping quoted strings and `/* ... */` comments).
///
/// For each `var(...)`, `fallback` is rewritten recursively first and passed as `Option<String>`.
/// If `resolve(target, rewritten_fallback)` returns `Some(replacement)`, the entire `var(...)`
/// call is replaced by `replacement`; otherwise it is preserved as `var(target[, rewritten_fb])`.
pub fn rewrite_raw_var_refs(
    raw: &str,
    depth: usize,
    resolve: &mut impl FnMut(&str, Option<String>) -> Option<String>,
) -> String {
    if depth > 12 || (!raw.contains("var(") && !raw.contains("VAR(") && !raw.contains("Var(")) {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len() + 32);
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push_str(&raw[start..i]);
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str(&raw[start..i]);
            continue;
        }
        let prev_is_ident = i > 0
            && (bytes[i - 1].is_ascii_alphanumeric()
                || bytes[i - 1] == b'_'
                || bytes[i - 1] == b'-');
        if !prev_is_ident && i + 4 <= bytes.len() && raw[i..i + 4].eq_ignore_ascii_case("var(") {
            if let Some(close_idx) = find_matching_paren(raw, i + 3) {
                let inner = &raw[i + 4..close_idx];
                let (target_raw, explicit_fb) = split_top_level_comma(inner);
                let target = target_raw.trim();
                let rewritten_fb = explicit_fb
                    .map(|fb| rewrite_raw_var_refs(fb.trim(), depth + 1, resolve));
                if let Some(replacement) = resolve(target, rewritten_fb.clone()) {
                    out.push_str(&replacement);
                } else if let Some(fb) = rewritten_fb {
                    out.push_str(&format!("var({target}, {fb})"));
                } else {
                    out.push_str(&format!("var({target})"));
                }
                i = close_idx + 1;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
