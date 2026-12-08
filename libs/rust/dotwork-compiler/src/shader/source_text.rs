//! A small WGSL tokenizer, enough to tell a kernel from a complete module and to list the functions
//! a lib defines. It skips comments (WGSL block comments nest), so a word in a comment never counts.
//! It doesn't check the grammar; naga does that.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    Number,
    Punct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token<'a> {
    pub kind: TokenKind,
    pub text: &'a str,
}

impl Token<'_> {
    fn is(&self, text: &str) -> bool {
        self.text == text
    }

    fn is_ident(&self) -> bool {
        self.kind == TokenKind::Ident
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

/// Splits WGSL into tokens. Bytes at or above 0x80 count as identifier characters, so a token never
/// splits a UTF-8 character and every `text` is a valid slice.
pub(crate) fn tokenize(source: &str) -> Vec<Token<'_>> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let at = |index: usize| -> u8 { if index < len { bytes[index] } else { 0 } };
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < len {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && at(i + 1) == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && at(i + 1) == b'*' {
            let mut depth = 1;
            i += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && at(i + 1) == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && at(i + 1) == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        let start = i;
        let kind = if is_ident_start(c) {
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            TokenKind::Ident
        } else if c.is_ascii_digit() || (c == b'.' && at(i + 1).is_ascii_digit()) {
            i += 1;
            // Digits, letters (suffixes, hex, exponents), `_`, `.`, and a sign right after an exponent
            // letter (`1e-3`, `0x1p+4`).
            while i < len {
                let d = bytes[i];
                let part = d.is_ascii_alphanumeric() || d == b'_' || d == b'.';
                let exponent_sign = (d == b'+' || d == b'-') && matches!(bytes[i - 1], b'e' | b'E' | b'p' | b'P');
                if !(part || exponent_sign) {
                    break;
                }
                i += 1;
            }
            TokenKind::Number
        } else {
            // ASCII punctuation: a non-ASCII byte starts an identifier, so this is a char boundary.
            i += 1;
            TokenKind::Punct
        };
        tokens.push(Token { kind, text: &source[start..i] });
    }
    tokens
}

/// Whether WGSL declares an entry point (`@vertex`, `@fragment` or `@compute`).
pub(crate) fn has_entry_point_attribute(source: &str) -> bool {
    tokenize(source).windows(2).any(|pair| {
        pair[0].is("@") && pair[1].is_ident() && matches!(pair[1].text, "vertex" | "fragment" | "compute")
    })
}

/// Whether WGSL declares a resource (`@group` or `@binding`).
pub(crate) fn has_binding_attribute(source: &str) -> bool {
    tokenize(source)
        .windows(2)
        .any(|pair| pair[0].is("@") && pair[1].is_ident() && matches!(pair[1].text, "group" | "binding"))
}

/// The names of the functions WGSL defines (`fn <name>`), in order.
pub(crate) fn wgsl_function_names(source: &str) -> Vec<String> {
    tokenize(source)
        .windows(2)
        .filter(|pair| pair[0].is_ident() && pair[0].is("fn") && pair[1].is_ident())
        .map(|pair| pair[1].text.to_string())
        .collect()
}

/// Line count the way an editor numbers lines: text without a trailing newline still has its last line.
pub(crate) fn line_count(text: &str) -> u32 {
    let newlines = text.bytes().filter(|b| *b == b'\n').count() as u32;
    if text.is_empty() || text.ends_with('\n') {
        newlines
    } else {
        newlines + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<&str> {
        tokenize(source).into_iter().map(|token| token.text).collect()
    }

    #[test]
    fn block_comments_nest_and_numbers_keep_exponents() {
        assert_eq!(texts("/* a /* b */ c */ fn shade() {}"), vec!["fn", "shade", "(", ")", "{", "}"]);
        assert_eq!(texts("x = 1.5e-3f;"), vec!["x", "=", "1.5e-3f", ";"]);
        assert_eq!(texts("a // b\nc"), vec!["a", "c"]);
    }

    #[test]
    fn finds_entry_points_bindings_and_functions() {
        let complete = "@group(0) @binding(1) var<uniform> p: P;\n@fragment fn fs_main() {}";
        assert!(has_entry_point_attribute(complete));
        assert!(has_binding_attribute(complete));
        let kernel = "// @fragment in a comment\nfn shade(uv: vec2f) -> vec4f { return vec4f(uv, 0.0, 1.0); }";
        assert!(!has_entry_point_attribute(kernel));
        assert!(!has_binding_attribute(kernel));
        assert_eq!(wgsl_function_names(kernel), vec!["shade".to_string()]);
    }

    #[test]
    fn lines_count_like_an_editor() {
        assert_eq!(line_count(""), 0);
        assert_eq!(line_count("a"), 1);
        assert_eq!(line_count("a\n"), 1);
        assert_eq!(line_count("a\nb"), 2);
    }
}
