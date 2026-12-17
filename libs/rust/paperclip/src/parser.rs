//! Recursive-descent parser for Paperclip (`.pc`) files with CSS expression preservation,
//! typed `[a, b]` lists and `{ k: v }` maps, `docco` comments (`/** @... */`), exclusive
//! `variant group = a | b`, `transition`, `blend`, `override`, `slot`/`insert`, and `Scene extends`.

use crate::ast::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "parse error at line {}, col {}: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

impl std::error::Error for ParseError {}

/// Reserved child-block keywords inside an element body. Shared between the parser and
/// `serialize.rs` (`write_element_inline`) so colliding element tags (e.g. SVG `<text>`)
/// always round-trip cleanly with backtick escaping.
pub(crate) const RESERVED_CHILD_KEYWORDS: &[&str] =
    &["text", "style", "slot", "insert", "override", "omit"];

/// Parse a `.pc` source string into a [`Document`] with deterministic node IDs.
pub fn parse_document(source: &str, file_id: &str) -> Result<Document, ParseError> {
    let mut parser = Parser::new(source, file_id);
    let mut doc = parser.parse_document()?;
    doc.lint_allows = extract_and_bind_lint_allows(source, &doc);
    Ok(doc)
}

/// Extract `// pc-allow(<rules>): <reason>` comments from `.pc` source (ignoring strings and
/// block comments) and bind each directive to its target AST node ID so serialization preserves it.
fn extract_and_bind_lint_allows(source: &str, doc: &Document) -> Vec<LintAllowDirective> {
    let mut directives: Vec<LintAllowDirective> = Vec::new();
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut str_quote: Option<u8> = None;
    let mut escape = false;
    let mut in_block_comment = false;
    let mut code_on_current_line = false;

    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();

        if in_block_comment {
            if b == b'*' && next == Some(b'/') {
                in_block_comment = false;
                i += 2;
                col += 2;
                continue;
            }
            if b == b'\n' {
                line += 1;
                col = 1;
                code_on_current_line = false;
            } else {
                col += 1;
            }
            i += 1;
            continue;
        }

        if let Some(q) = str_quote {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == q {
                str_quote = None;
            }
            if b == b'\n' {
                line += 1;
                col = 1;
                code_on_current_line = false;
            } else {
                col += 1;
            }
            i += 1;
            continue;
        }

        if b == b'/' && next == Some(b'*') {
            in_block_comment = true;
            i += 2;
            col += 2;
            continue;
        }

        if b == b'/' && next == Some(b'/') {
            let start_pos = i;
            let start_line = line;
            let start_col = col;
            let mut end_pos = i + 2;
            while end_pos < bytes.len() && bytes[end_pos] != b'\n' {
                end_pos += 1;
            }
            let comment_body = source[i + 2..end_pos].trim();
            if let Some(rest) = comment_body
                .strip_prefix("pc-allow")
                .or_else(|| comment_body.strip_prefix("pc-ignore"))
            {
                let rest_trimmed = rest.trim_start();
                let is_directive = comment_body.starts_with("pc-allow")
                    && (rest.is_empty()
                        || rest.starts_with('(')
                        || rest.starts_with(':')
                        || rest.starts_with(char::is_whitespace))
                    || comment_body.starts_with("pc-ignore")
                        && (rest.is_empty()
                            || rest.starts_with('(')
                            || rest.starts_with(':')
                            || rest.starts_with(char::is_whitespace));
                if is_directive {
                    let (rules, reason) = parse_pc_allow_body(comment_body, rest_trimmed);
                    let target_line = if code_on_current_line {
                        start_line
                    } else {
                        find_next_code_line(source, end_pos, start_line)
                    };
                    directives.push(LintAllowDirective {
                        rules,
                        reason,
                        raw: Some(comment_body.to_string()),
                        line: start_line,
                        target_line,
                        target_id: None,
                        span: Span {
                            start: start_pos,
                            end: end_pos,
                            line: start_line,
                            col: start_col,
                        },
                    });
                }
            }
            i = end_pos;
            col += end_pos - start_pos;
            continue;
        }

        if b == b'"' || b == b'\'' {
            str_quote = Some(b);
            code_on_current_line = true;
            i += 1;
            col += 1;
            continue;
        }

        if b == b'\n' {
            line += 1;
            col = 1;
            code_on_current_line = false;
        } else {
            if !b.is_ascii_whitespace() {
                code_on_current_line = true;
            }
            col += 1;
        }
        i += 1;
    }

    if !directives.is_empty() {
        let mut line_to_id: std::collections::HashMap<usize, String> =
            std::collections::HashMap::new();
        collect_ast_line_ids(doc, &mut line_to_id);
        for d in &mut directives {
            if let Some(id) = line_to_id.get(&d.target_line) {
                d.target_id = Some(id.clone());
            }
        }
    }

    directives
}

fn parse_pc_allow_body(full: &str, rest: &str) -> (Vec<String>, String) {
    // Canonical syntax: `pc-allow(rule-a, rule-b): reason`
    if !full.starts_with("pc-allow") {
        // Legacy/malformed `pc-ignore` -> leave empty so linter guides toward `pc-allow(<rule>): <reason>`.
        return (Vec::new(), String::new());
    }
    let Some(after_open) = rest.strip_prefix('(') else {
        return (Vec::new(), String::new());
    };
    let Some((rules_part, after_close)) = after_open.split_once(')') else {
        return (Vec::new(), String::new());
    };
    let rules: Vec<String> = rules_part
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let after_close = after_close.trim_start();
    let reason = after_close
        .strip_prefix(':')
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    (rules, reason)
}

fn find_next_code_line(source: &str, from_byte: usize, current_line: usize) -> usize {
    let tail = &source[from_byte..];
    let mut line = current_line;
    let mut in_block_comment = false;
    for raw_line in tail.split('\n').skip(1) {
        line += 1;
        let mut s = raw_line.trim();
        loop {
            if in_block_comment {
                if let Some(idx) = s.find("*/") {
                    in_block_comment = false;
                    s = s[idx + 2..].trim_start();
                    continue;
                }
                s = "";
                break;
            }
            if s.is_empty() || s.starts_with("//") {
                s = "";
                break;
            }
            if let Some(after_open) = s.strip_prefix("/*") {
                if let Some(idx) = after_open.find("*/") {
                    s = after_open[idx + 2..].trim_start();
                    continue;
                }
                in_block_comment = true;
                s = "";
                break;
            }
            break;
        }
        if !s.is_empty() {
            return line;
        }
    }
    current_line + 1
}

fn collect_ast_line_ids(doc: &Document, out: &mut std::collections::HashMap<usize, String>) {
    let mut record = |line: usize, id: &str| {
        if line > 0 && !id.is_empty() {
            out.entry(line).or_insert_with(|| id.to_string());
        }
    };
    for imp in &doc.imports {
        record(imp.span.line, &imp.id);
    }
    for td in &doc.types {
        record(td.span.line, &td.id);
    }
    for tok in &doc.tokens {
        record(tok.span.line, &tok.id);
    }
    for font in &doc.fonts {
        record(font.span.line, &font.id);
    }
    for st in &doc.styles {
        record(st.span.line, &st.id);
        for d in &st.declarations {
            record(d.span.line, &d.id);
        }
    }
    for trig in &doc.triggers {
        record(trig.span.line, &trig.id);
    }
    for tr in &doc.transitions {
        record(tr.span.line, &tr.id);
    }
    for ns in &doc.namespaces {
        collect_ns_line_ids(ns, out);
    }
    for comp in &doc.components {
        out.entry(comp.span.line)
            .or_insert_with(|| comp.id.clone());
        for p in &comp.props {
            out.entry(p.span.line).or_insert_with(|| p.id.clone());
        }
        for v in &comp.variants {
            out.entry(v.span.line).or_insert_with(|| v.id.clone());
        }
        if let Some(ref el) = comp.render {
            collect_el_line_ids(el, out);
        }
    }
    for frame in &doc.frames {
        collect_el_line_ids(frame, out);
    }
}

fn collect_ns_line_ids(ns: &NamespaceDecl, out: &mut std::collections::HashMap<usize, String>) {
    out.entry(ns.span.line).or_insert_with(|| ns.id.clone());
    for tok in &ns.tokens {
        out.entry(tok.span.line).or_insert_with(|| tok.id.clone());
    }
    for st in &ns.styles {
        out.entry(st.span.line).or_insert_with(|| st.id.clone());
        for d in &st.declarations {
            out.entry(d.span.line).or_insert_with(|| d.id.clone());
        }
    }
    for child in &ns.namespaces {
        collect_ns_line_ids(child, out);
    }
}

fn collect_el_line_ids(el: &ElementNode, out: &mut std::collections::HashMap<usize, String>) {
    if el.span.line > 0 && !el.id.is_empty() {
        out.entry(el.span.line).or_insert_with(|| el.id.clone());
    }
    for st in &el.styles {
        if st.span.line > 0 && !st.id.is_empty() {
            out.entry(st.span.line).or_insert_with(|| st.id.clone());
        }
        for d in &st.declarations {
            if d.span.line > 0 && !d.id.is_empty() {
                out.entry(d.span.line).or_insert_with(|| d.id.clone());
            }
        }
    }
    for ov in &el.overrides {
        if ov.span.line > 0 && !ov.id.is_empty() {
            out.entry(ov.span.line).or_insert_with(|| ov.id.clone());
        }
        for st in &ov.styles {
            if st.span.line > 0 && !st.id.is_empty() {
                out.entry(st.span.line).or_insert_with(|| st.id.clone());
            }
            for d in &st.declarations {
                if d.span.line > 0 && !d.id.is_empty() {
                    out.entry(d.span.line).or_insert_with(|| d.id.clone());
                }
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_el_line_ids(cel, out),
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    if st.span.line > 0 && !st.id.is_empty() {
                        out.entry(st.span.line).or_insert_with(|| st.id.clone());
                    }
                    for d in &st.declarations {
                        if d.span.line > 0 && !d.id.is_empty() {
                            out.entry(d.span.line).or_insert_with(|| d.id.clone());
                        }
                    }
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_el_line_ids(nel, out);
                    }
                }
            }
        }
    }
}

/// Close any unclosed string literal (`"..."` or `'...'`), block comment, or `(` / `[` / `{`
/// delimiters on a partial `.pc` buffer so streaming LLM tokens or mid-keystroke IDE edits
/// produce a parseable AST prefix.
fn close_streaming_delimiters(partial: &str) -> String {
    let mut out = String::with_capacity(partial.len() + 16);
    let mut stack: Vec<char> = Vec::new();
    let mut str_quote: Option<char> = None;
    let mut escape = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let chars: Vec<char> = partial.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        out.push(ch);

        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if ch == '*' && next == Some('/') {
                out.push('/');
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = str_quote {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == q {
                str_quote = None;
            }
            i += 1;
            continue;
        }

        if ch == '/' && next == Some('/') {
            out.push('/');
            in_line_comment = true;
            i += 2;
            continue;
        }
        if ch == '/' && next == Some('*') {
            out.push('*');
            in_block_comment = true;
            i += 2;
            continue;
        }
        if ch == '"' || ch == '\'' {
            str_quote = Some(ch);
        } else if ch == '{' {
            stack.push('}');
        } else if ch == '(' {
            stack.push(')');
        } else if ch == '[' {
            stack.push(']');
        } else if (ch == '}' || ch == ')' || ch == ']') && stack.last().copied() == Some(ch) {
            stack.pop();
        }
        i += 1;
    }

    if in_block_comment {
        out.push_str(" */");
    }
    if let Some(q) = str_quote {
        if escape {
            // Avoid escaping the synthetic closing quote when stream ends right after `\`
            out.push(q);
        }
        out.push(q);
    }
    while let Some(close) = stack.pop() {
        if close == '}' {
            out.push('\n');
        }
        out.push(close);
    }
    out
}

/// Tolerant streaming parser for live IDE typing and frontier-model token streaming.
/// Returns `Ok((doc, recovered))` where `recovered == false` means `source` parsed verbatim and
/// `recovered == true` means a valid prefix was auto-closed without blanking the live canvas.
pub fn parse_document_streaming(
    source: &str,
    file_id: &str,
) -> Result<(Document, bool), ParseError> {
    let first_err = match parse_document(source, file_id) {
        Ok(doc) => return Ok((doc, false)),
        Err(e) => e,
    };

    // Attempt 1: auto-close delimiters directly on the current buffer
    let closed = close_streaming_delimiters(source);
    if let Ok(doc) = parse_document(&closed, file_id) {
        return Ok((doc, true));
    }

    // Attempt 2: trim up to 6 trailing incomplete lines and close delimiters cleanly
    let lines: Vec<&str> = source.lines().collect();
    let max_trim = lines.len().min(6);
    for trim in 1..=max_trim {
        let prefix = lines[..lines.len() - trim].join("\n");
        if prefix.trim().is_empty() {
            break;
        }
        let candidate = close_streaming_delimiters(&prefix);
        if let Ok(doc) = parse_document(&candidate, file_id) {
            return Ok((doc, true));
        }
    }

    Err(first_err)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
    file_id: String,
    id_scope: Vec<String>,
    scope_counters: std::collections::HashMap<(String, String), usize>,
    depth: usize,
}

const MAX_PARSE_DEPTH: usize = 128;

impl<'a> Parser<'a> {
    fn new(src: &'a str, file_id: &str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
            file_id: file_id.to_string(),
            id_scope: Vec::new(),
            scope_counters: std::collections::HashMap::new(),
            depth: 0,
        }
    }

    fn with_depth<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err(self.err("maximum nesting depth exceeded"));
        }
        self.depth += 1;
        let res = f(self);
        self.depth -= 1;
        res
    }

    fn alloc_id(&mut self, kind: &str) -> String {
        let scope_path = self.id_scope.join("/");
        let counter = self
            .scope_counters
            .entry((scope_path.clone(), kind.to_string()))
            .or_insert(0);
        let id = *counter;
        *counter += 1;
        // Deterministic short 8-hex FNV-1a hash of (file_id, scope_path, kind) + per-scope ordinal.
        // Scoping by component/namespace + kind ensures inserting tokens or editing one component
        // never shifts `source_id`s inside sibling components (stabilizing pins & selective undo).
        let mut h: u32 = 2166136261;
        for b in self.file_id.as_bytes() {
            h ^= *b as u32;
            h = h.wrapping_mul(16777619);
        }
        if !scope_path.is_empty() {
            h ^= b'/' as u32;
            h = h.wrapping_mul(16777619);
            for b in scope_path.as_bytes() {
                h ^= *b as u32;
                h = h.wrapping_mul(16777619);
            }
        }
        h ^= b':' as u32;
        h = h.wrapping_mul(16777619);
        for b in kind.as_bytes() {
            h ^= *b as u32;
            h = h.wrapping_mul(16777619);
        }
        format!("{h:08x}-{id}")
    }

    fn span_here(&self) -> Span {
        Span {
            start: self.pos,
            end: self.pos,
            line: self.line,
            col: self.col,
        }
    }

    fn span_from(&self, start: Span) -> Span {
        Span {
            start: start.start,
            end: self.pos,
            line: start.line,
            col: start.col,
        }
    }

    fn err(&self, message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
            span: self.span_here(),
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_str(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn advance_n(&mut self, n: usize) {
        for _ in 0..n {
            self.advance();
        }
    }

    /// Skip whitespace and non-doc comments (`// ...`, `/* ... */` where not `/**`).
    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(c) = self.peek() {
                if c.is_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.peek_str("//") {
                while let Some(c) = self.advance() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.peek_str("/*") && !self.peek_str("/**") {
                self.advance_n(2);
                while !self.is_eof() && !self.peek_str("*/") {
                    self.advance();
                }
                if self.peek_str("*/") {
                    self.advance_n(2);
                }
                continue;
            }
            // Empty `/**/` comment
            if self.peek_str("/**/") {
                self.advance_n(4);
                continue;
            }
            break;
        }
    }

    fn skip_horizontal_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\r' {
                self.advance();
            } else {
                break;
            }
        }
    }

    /// Parse optional `/** ... */` docco comment. Multiple adjacent doc comments merge.
    fn parse_optional_doc_comment(&mut self) -> Result<Option<DocComment>, ParseError> {
        self.skip_ws_and_comments();
        if !self.peek_str("/**") || self.peek_str("/**/") {
            return Ok(None);
        }
        let mut combined = DocComment::default();
        while self.peek_str("/**") && !self.peek_str("/**/") {
            self.advance_n(3);
            let start = self.pos;
            while !self.is_eof() && !self.peek_str("*/") {
                self.advance();
            }
            if !self.peek_str("*/") {
                return Err(self.err("unterminated doc comment `/** ... */`"));
            }
            let raw = &self.src[start..self.pos];
            self.advance_n(2);
            let parsed = parse_docco_body(raw)?;
            if !parsed.text.is_empty() {
                if !combined.text.is_empty() {
                    combined.text.push('\n');
                }
                combined.text.push_str(&parsed.text);
            }
            combined.annotations.extend(parsed.annotations);
            self.skip_ws_and_comments();
        }
        Ok(Some(combined))
    }

    fn peek_keyword(&self, kw: &str) -> bool {
        if !self.src[self.pos..].starts_with(kw) {
            return false;
        }
        let after = &self.src[self.pos + kw.len()..];
        match after.chars().next() {
            None => true,
            Some(c) => !is_ident_continue(c),
        }
    }

    fn eat_keyword(&mut self, kw: &str) -> bool {
        self.skip_ws_and_comments();
        if self.peek_keyword(kw) {
            self.advance_n(kw.chars().count());
            true
        } else {
            false
        }
    }

    fn expect_char(&mut self, expected: char) -> Result<(), ParseError> {
        self.skip_ws_and_comments();
        match self.peek() {
            Some(c) if c == expected => {
                self.advance();
                Ok(())
            }
            Some(c) => Err(self.err(format!("expected `{expected}`, found `{c}`"))),
            None => Err(self.err(format!("expected `{expected}`, found end of file"))),
        }
    }

    fn parse_ident(&mut self) -> Result<String, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        match self.peek() {
            Some(c) if is_ident_start(c) => {
                self.advance();
            }
            Some(c) => return Err(self.err(format!("expected identifier, found `{c}`"))),
            None => return Err(self.err("expected identifier, found end of file")),
        }
        while let Some(c) = self.peek() {
            if is_ident_continue(c) {
                self.advance();
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }

    /// Parse a CSS property name (supports `--custom-prop`, `grid-template-columns`, `font_size`, etc.).
    fn parse_decl_key(&mut self) -> Result<String, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        match self.peek() {
            Some(c) if is_decl_key_start(c) => {
                self.advance();
            }
            Some(c) => return Err(self.err(format!("expected declaration name, found `{c}`"))),
            None => return Err(self.err("expected declaration name, found end of file")),
        }
        while let Some(c) = self.peek() {
            if is_decl_key_continue(c) {
                self.advance();
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_dotted_decl_key(&mut self) -> Result<String, ParseError> {
        let mut s = self.parse_decl_key()?;
        while self.peek() == Some('.') {
            self.advance();
            s.push('.');
            s.push_str(&self.parse_decl_key()?);
        }
        Ok(s)
    }

    fn parse_ref_path(&mut self) -> Result<RefPath, ParseError> {
        let mut segments = vec![self.parse_decl_key()?];
        while self.peek() == Some('.') {
            self.advance();
            segments.push(self.parse_decl_key()?);
        }
        Ok(RefPath { segments })
    }

    fn parse_string(&mut self) -> Result<String, ParseError> {
        self.skip_ws_and_comments();
        let quote = match self.peek() {
            Some(q @ ('"' | '\'')) => {
                self.advance();
                q
            }
            _ => return Err(self.err("expected string literal")),
        };
        let mut out = String::new();
        while let Some(c) = self.advance() {
            if c == quote {
                return Ok(out);
            }
            if c == '\\' {
                match self.advance() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('\'') => out.push('\''),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return Err(self.err("unterminated escape in string literal")),
                }
            } else {
                out.push(c);
            }
        }
        Err(self.err("unterminated string literal"))
    }

    fn parse_document(&mut self) -> Result<Document, ParseError> {
        let mut doc = Document {
            id: self.alloc_id("doc"),
            ..Document::default()
        };

        loop {
            let doc_comment = self.parse_optional_doc_comment()?;
            self.skip_ws_and_comments();
            if self.is_eof() {
                break;
            }

            if self.eat_keyword("target") {
                let target = self.parse_target_path()?;
                doc.target = Some(target);
                if self.peek() == Some(';') {
                    self.advance();
                }
                continue;
            }

            if self.eat_keyword("import") {
                let imp = self.parse_import()?;
                doc.imports.push(imp);
                continue;
            }

            let start = self.span_here();
            let is_public = self.eat_keyword("public");
            self.skip_ws_and_comments();

            if self.eat_keyword("token") {
                self.skip_ws_and_comments();
                if self.eat_keyword("variant") {
                    doc.token_variants
                        .push(self.parse_token_variant_block(start)?);
                } else if self.peek() == Some('{') {
                    doc.tokens
                        .extend(self.parse_token_block(is_public, doc_comment)?);
                } else {
                    doc.tokens
                        .push(self.parse_token(is_public, doc_comment, start)?);
                }
            } else if self.eat_keyword("type") {
                doc.types
                    .push(self.parse_type_decl(is_public, doc_comment, start)?);
            } else if self.eat_keyword("font") {
                doc.fonts
                    .push(self.parse_font_decl(is_public, doc_comment, start)?);
            } else if self.eat_keyword("variant") {
                doc.variants
                    .push(self.parse_doc_variant(is_public, doc_comment, start)?);
            } else if self.eat_keyword("namespace") {
                doc.namespaces
                    .push(self.parse_namespace(is_public, start)?);
            } else if self.eat_keyword("style") {
                doc.styles.push(self.parse_style_block(is_public, start)?);
            } else if self.eat_keyword("trigger") {
                doc.triggers.push(self.parse_trigger(is_public, start)?);
            } else if self.eat_keyword("transition") {
                doc.transitions
                    .push(self.parse_named_transition(is_public, doc_comment, start)?);
            } else if self.eat_keyword("component") {
                doc.components
                    .push(self.parse_component(is_public, doc_comment, start)?);
            } else if !is_public {
                // Top-level standalone frame / element
                let el = self.parse_element(doc_comment)?;
                doc.frames.push(el);
            } else {
                return Err(self.err(
                    "expected `token`, `type`, `font`, `variant`, `namespace`, `style`, `trigger`, `transition`, or `component` after `public`",
                ));
            }
        }

        Ok(doc)
    }

    fn parse_namespace(
        &mut self,
        is_public: bool,
        start: Span,
    ) -> Result<NamespaceDecl, ParseError> {
        self.with_depth(|this| this.parse_namespace_inner(is_public, start))
    }

    fn parse_namespace_inner(
        &mut self,
        is_public: bool,
        start: Span,
    ) -> Result<NamespaceDecl, ParseError> {
        let name = self.parse_ident()?;
        self.expect_char('{')?;
        self.id_scope.push(format!("ns:{name}"));
        let res = (|| {
            let mut ns = NamespaceDecl {
                id: self.alloc_id("ns"),
                is_public,
                name,
                span: start,
                ..NamespaceDecl::default()
            };
            loop {
                let item_doc = self.parse_optional_doc_comment()?;
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.is_eof() {
                    return Err(self.err("unterminated `namespace` block"));
                }
                let item_start = self.span_here();
                let item_public = self.eat_keyword("public") || is_public;
                self.skip_ws_and_comments();
                if self.eat_keyword("token") {
                    self.skip_ws_and_comments();
                    if self.eat_keyword("variant") {
                        ns.token_variants
                            .push(self.parse_token_variant_block(item_start)?);
                    } else if self.peek() == Some('{') {
                        ns.tokens
                            .extend(self.parse_token_block(item_public, item_doc)?);
                    } else {
                        ns.tokens
                            .push(self.parse_token(item_public, item_doc, item_start)?);
                    }
                } else if self.eat_keyword("type") {
                    ns.types
                        .push(self.parse_type_decl(item_public, item_doc, item_start)?);
                } else if self.eat_keyword("font") {
                    ns.fonts
                        .push(self.parse_font_decl(item_public, item_doc, item_start)?);
                } else if self.eat_keyword("variant") {
                    ns.variants
                        .push(self.parse_doc_variant(item_public, item_doc, item_start)?);
                } else if self.eat_keyword("style") {
                    ns.styles.push(self.parse_style_block(item_public, item_start)?);
                } else if self.eat_keyword("trigger") {
                    ns.triggers.push(self.parse_trigger(item_public, item_start)?);
                } else if self.eat_keyword("transition") {
                    ns.transitions
                        .push(self.parse_named_transition(item_public, item_doc, item_start)?);
                } else if self.eat_keyword("namespace") {
                    ns.namespaces
                        .push(self.parse_namespace(item_public, item_start)?);
                } else {
                    return Err(self.err(
                        "expected `token`, `type`, `font`, `style`, `trigger`, `transition`, or `namespace` inside `namespace`",
                    ));
                }
            }
            ns.span = self.span_from(start);
            Ok(ns)
        })();
        self.id_scope.pop();
        res
    }

    fn parse_target_path(&mut self) -> Result<String, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.') {
                self.advance();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected target name after `target` (e.g. `html`, `dotwork/skin`, `dotwork/brushwork`)"));
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_import(&mut self) -> Result<ImportDecl, ParseError> {
        let start = self.span_here();
        let path = self.parse_string()?;
        if !self.eat_keyword("as") {
            return Err(self.err("expected `as <namespace>` in import declaration"));
        }
        let namespace = self.parse_ident()?;
        if self.peek() == Some(';') {
            self.advance();
        }
        Ok(ImportDecl {
            id: self.alloc_id("import"),
            path,
            namespace,
            span: self.span_from(start),
        })
    }

    fn parse_token(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<TokenDecl, ParseError> {
        let name = self.parse_decl_key()?;
        self.skip_horizontal_ws();
        let mut type_expr = None;
        if self.peek() == Some(':') {
            // Disambiguate `token gap: length = 8px` (typed) vs legacy `token ink: #111` (value).
            let saved = (self.pos, self.line, self.col);
            self.advance();
            if let Ok(te) = self.parse_type_expr(0) {
                self.skip_horizontal_ws();
                if self.peek() == Some('=') {
                    self.advance();
                    type_expr = Some(te);
                } else {
                    self.pos = saved.0;
                    self.line = saved.1;
                    self.col = saved.2;
                    self.advance(); // consume `:` as legacy value separator
                }
            } else {
                self.pos = saved.0;
                self.line = saved.1;
                self.col = saved.2;
                self.advance(); // consume `:` as legacy value separator
            }
        } else if self.peek() == Some('=') {
            self.advance();
        }
        let value = self.parse_decl_value_until_line_or_semi(false)?;
        Ok(TokenDecl {
            id: self.alloc_id("token"),
            is_public,
            name,
            type_expr,
            value,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_token_block(
        &mut self,
        is_public: bool,
        block_doc: Option<DocComment>,
    ) -> Result<Vec<TokenDecl>, ParseError> {
        self.expect_char('{')?;
        let mut out = Vec::new();
        let mut first = true;
        loop {
            let entry_doc = self.parse_optional_doc_comment()?;
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `token { ... }` block"));
            }
            let entry_start = self.span_here();
            let entry_pub = self.eat_keyword("public") || is_public;
            let name = self.parse_decl_key()?;
            self.skip_horizontal_ws();
            let mut type_expr = None;
            if self.peek() == Some(':') {
                let saved = (self.pos, self.line, self.col);
                self.advance();
                if let Ok(te) = self.parse_type_expr(0) {
                    self.skip_horizontal_ws();
                    if self.peek() == Some('=') {
                        self.advance();
                        type_expr = Some(te);
                    } else {
                        self.pos = saved.0;
                        self.line = saved.1;
                        self.col = saved.2;
                        self.advance();
                    }
                } else {
                    self.pos = saved.0;
                    self.line = saved.1;
                    self.col = saved.2;
                    self.advance();
                }
            } else if self.peek() == Some('=') {
                self.advance();
            } else {
                return Err(self.err("expected `:` or `=` inside `token { ... }` block"));
            }
            let value = self.parse_decl_value_until_line_or_semi(false)?;
            let doc = entry_doc.or_else(|| if first { block_doc.clone() } else { None });
            first = false;
            out.push(TokenDecl {
                id: self.alloc_id("token"),
                is_public: entry_pub,
                name,
                type_expr,
                value,
                doc,
                span: self.span_from(entry_start),
            });
        }
        Ok(out)
    }

    fn parse_type_decl(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<TypeDecl, ParseError> {
        let name = self.parse_ident()?;
        self.expect_char('=')?;
        let ty = self.parse_type_expr(0)?;
        self.skip_horizontal_ws();
        if self.peek() == Some(';') {
            self.advance();
        }
        Ok(TypeDecl {
            id: self.alloc_id("type"),
            is_public,
            name,
            ty,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_type_expr(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        if depth > 64 {
            return Err(self.err("type expression nesting limit exceeded"));
        }
        self.skip_ws_and_comments();
        // Allow optional leading `|` for multi-line union formatting.
        if self.peek() == Some('|') {
            self.advance();
        }
        let first = self.parse_type_postfix(depth + 1)?;
        let mut variants = vec![first];
        loop {
            let saved = (self.pos, self.line, self.col);
            self.skip_ws_and_comments();
            if self.peek() == Some('|') {
                self.advance();
                variants.push(self.parse_type_postfix(depth + 1)?);
            } else {
                self.pos = saved.0;
                self.line = saved.1;
                self.col = saved.2;
                break;
            }
        }
        if variants.len() == 1 {
            return Ok(variants.pop().unwrap());
        }
        // Normalize `T | null` (or `A | B | null`) into `TypeExpr::Optional`.
        let mut saw_null = false;
        let mut non_null = Vec::with_capacity(variants.len());
        for v in variants {
            if matches!(&v, TypeExpr::Named { path } if path.segments.len() == 1 && path.segments[0] == "null") {
                saw_null = true;
            } else {
                non_null.push(v);
            }
        }
        if saw_null && !non_null.is_empty() {
            let inner = if non_null.len() == 1 {
                non_null.pop().unwrap()
            } else {
                TypeExpr::Union { variants: non_null }
            };
            return Ok(TypeExpr::Optional {
                inner: Box::new(inner),
            });
        }
        Ok(TypeExpr::Union { variants: non_null })
    }

    fn parse_type_postfix(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        let mut ty = self.parse_type_primary(depth)?;
        loop {
            if self.peek_str("[]") {
                self.advance_n(2);
                ty = TypeExpr::Array {
                    element: Box::new(ty),
                };
            } else if self.peek() == Some('?') {
                self.advance();
                ty = TypeExpr::Optional {
                    inner: Box::new(ty),
                };
            } else {
                break;
            }
        }
        Ok(ty)
    }

    fn parse_type_primary(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        if depth > 64 {
            return Err(self.err("type expression nesting limit exceeded"));
        }
        self.skip_ws_and_comments();
        match self.peek() {
            Some('(') => {
                self.advance();
                let inner = self.parse_type_expr(depth + 1)?;
                self.expect_char(')')?;
                Ok(inner)
            }
            Some('{') => self.parse_type_record(depth + 1),
            Some('[') => self.parse_type_tuple(depth + 1),
            Some('"' | '\'') => Ok(TypeExpr::Literal {
                value: TypeLiteral::Str(self.parse_string()?),
            }),
            Some(c) if c.is_ascii_digit() || (c == '-' && self.peek_digit_after_minus()) => {
                self.parse_type_number_literal()
            }
            Some(c) if is_ident_start(c) => {
                let first = self.parse_ident()?;
                let mut segments = vec![first];
                while self.peek() == Some('.') {
                    self.advance();
                    segments.push(self.parse_ident()?);
                }
                if segments.len() == 1 {
                    match segments[0].as_str() {
                        "true" => {
                            return Ok(TypeExpr::Literal {
                                value: TypeLiteral::Bool(true),
                            });
                        }
                        "false" => {
                            return Ok(TypeExpr::Literal {
                                value: TypeLiteral::Bool(false),
                            });
                        }
                        other => {
                            if let Some(p) = PrimitiveType::from_name(other) {
                                return Ok(TypeExpr::Primitive { primitive: p });
                            }
                        }
                    }
                }
                Ok(TypeExpr::Named {
                    path: RefPath { segments },
                })
            }
            Some(c) => Err(self.err(format!("unexpected character `{c}` in type expression"))),
            None => Err(self.err("unexpected end of file in type expression")),
        }
    }

    fn parse_type_record(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        self.expect_char('{')?;
        let mut fields = Vec::new();
        loop {
            let field_doc = self.parse_optional_doc_comment()?;
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated record type `{ ... }`"));
            }
            let f_start = self.span_here();
            let name = self.parse_decl_key()?;
            self.skip_horizontal_ws();
            let optional = if self.peek() == Some('?') {
                self.advance();
                true
            } else {
                false
            };
            self.expect_char(':')?;
            let ty = self.parse_type_expr(depth + 1)?;
            self.skip_horizontal_ws();
            let constraints = if self.eat_keyword("where") {
                self.skip_ws_and_comments();
                self.parse_constraint_block()?
            } else {
                Vec::new()
            };
            fields.push(TypeField {
                name,
                optional,
                ty,
                doc: field_doc,
                constraints,
                span: self.span_from(f_start),
            });
            self.skip_ws_and_comments();
            if matches!(self.peek(), Some(',' | ';')) {
                self.advance();
            }
        }
        Ok(TypeExpr::Record { fields })
    }

    fn parse_type_tuple(&mut self, depth: usize) -> Result<TypeExpr, ParseError> {
        self.expect_char('[')?;
        let mut elements = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(']') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated tuple type `[ ... ]`"));
            }
            elements.push(self.parse_type_expr(depth + 1)?);
            self.skip_ws_and_comments();
            if self.peek() == Some(',') {
                self.advance();
            } else if self.peek() == Some(']') {
                self.advance();
                break;
            } else {
                return Err(self.err("expected `,` or `]` in tuple type"));
            }
        }
        Ok(TypeExpr::Tuple { elements })
    }

    fn parse_type_number_literal(&mut self) -> Result<TypeExpr, ParseError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.advance();
        }
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.advance();
            } else if c == '.' && !is_float {
                is_float = true;
                self.advance();
            } else {
                break;
            }
        }
        let slice = &self.src[start..self.pos];
        if !is_float {
            if let Ok(i) = slice.parse::<i64>() {
                return Ok(TypeExpr::Literal {
                    value: TypeLiteral::Int(i),
                });
            }
        }
        let n: f64 = slice
            .parse()
            .map_err(|_| self.err(format!("invalid numeric literal `{slice}` in type")))?;
        Ok(TypeExpr::Literal {
            value: TypeLiteral::Number(n),
        })
    }

    fn parse_constraint_block(&mut self) -> Result<Vec<Decl>, ParseError> {
        self.expect_char('{')?;
        let mut constraints = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated constraint block `{ ... }`"));
            }
            let c_start = self.span_here();
            let key = self.parse_decl_key()?;
            self.expect_char(':')?;
            let val = self.parse_constraint_value()?;
            constraints.push(Decl {
                id: self.alloc_id("constraint"),
                name: key,
                value: val,
                span: self.span_from(c_start),
            });
            self.skip_horizontal_ws();
            if matches!(self.peek(), Some(',' | ';')) {
                self.advance();
            }
        }
        Ok(constraints)
    }

    fn parse_doc_variant(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<DocVariantDecl, ParseError> {
        let name = self.parse_ident()?;
        self.skip_ws_and_comments();
        let triggers = if self.eat_keyword("trigger") {
            self.parse_trigger_body()?
        } else {
            Vec::new()
        };
        if self.peek() == Some(';') {
            self.advance();
        }
        Ok(DocVariantDecl {
            id: self.alloc_id("dvar"),
            is_public,
            name,
            triggers,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_token_variant_block(
        &mut self,
        start: Span,
    ) -> Result<TokenVariantBlock, ParseError> {
        let mut variant_combos = Vec::new();
        loop {
            let mut and_group = Vec::new();
            loop {
                and_group.push(self.parse_ref_path()?);
                self.skip_ws_and_comments();
                if self.peek() == Some('+') {
                    self.advance();
                    continue;
                }
                break;
            }
            variant_combos.push(and_group);
            self.skip_ws_and_comments();
            if self.peek() == Some(',') {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_char('{')?;
        let mut overrides = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `token variant` block"));
            }
            let ov_start = self.span_here();
            let target = self.parse_ref_path()?;
            self.skip_horizontal_ws();
            if matches!(self.peek(), Some(':' | '=')) {
                self.advance();
            } else {
                return Err(self.err("expected `:` or `=` in `token variant` override"));
            }
            let value = self.parse_decl_value_until_line_or_semi(false)?;
            overrides.push(TokenVariantOverride {
                id: self.alloc_id("tokov"),
                target,
                value,
                span: self.span_from(ov_start),
            });
        }
        Ok(TokenVariantBlock {
            id: self.alloc_id("tokvar"),
            variant_combos,
            overrides,
            span: self.span_from(start),
        })
    }

    fn parse_trigger(&mut self, is_public: bool, start: Span) -> Result<TriggerDecl, ParseError> {
        let name = self.parse_ident()?;
        let combos = self.parse_trigger_body()?;
        Ok(TriggerDecl {
            id: self.alloc_id("trigger"),
            is_public,
            name,
            combos,
            span: self.span_from(start),
        })
    }

    fn parse_trigger_body(&mut self) -> Result<Vec<Vec<TriggerAtom>>, ParseError> {
        self.expect_char('{')?;
        let mut combos = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            let mut combo = Vec::new();
            loop {
                self.skip_horizontal_ws();
                let atom = match self.peek() {
                    Some('"' | '\'') => TriggerAtom::Str(self.parse_string()?),
                    Some(_) if self.peek_keyword("true") => {
                        self.eat_keyword("true");
                        TriggerAtom::Bool(true)
                    }
                    Some(_) if self.peek_keyword("false") => {
                        self.eat_keyword("false");
                        TriggerAtom::Bool(false)
                    }
                    Some(_) => {
                        let path = self.parse_ref_path()?;
                        self.skip_horizontal_ws();
                        if self.peek() == Some('(') && path.segments.len() == 1 {
                            self.advance();
                            let args = self.with_depth(|this| this.parse_call_args())?;
                            TriggerAtom::Call {
                                name: path.segments[0].clone(),
                                args,
                            }
                        } else if let Some(op) = self.eat_compare_op() {
                            self.skip_horizontal_ws();
                            let right = self.parse_single_expr()?;
                            TriggerAtom::Compare {
                                left: path,
                                op,
                                right,
                            }
                        } else {
                            TriggerAtom::Reference(path)
                        }
                    }
                    None => return Err(self.err("unterminated trigger block")),
                };
                combo.push(atom);
                self.skip_horizontal_ws();
                if self.peek() == Some('+') {
                    self.advance();
                    continue;
                }
                break;
            }
            combos.push(combo);
            self.skip_horizontal_ws();
            if matches!(self.peek(), Some(',' | ';')) {
                self.advance();
            }
        }
        Ok(combos)
    }

    fn eat_compare_op(&mut self) -> Option<String> {
        for op in [">=", "<=", "==", "!=", ">", "<"] {
            if self.peek_str(op) {
                self.advance_n(op.len());
                return Some(op.to_string());
            }
        }
        None
    }

    fn parse_font_decl(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<FontDecl, ParseError> {
        self.skip_ws_and_comments();
        let name = if matches!(self.peek(), Some('"' | '\'')) {
            self.parse_string()?
        } else {
            self.parse_ident()?
        };
        self.expect_char('{')?;
        let mut props = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `font` block"));
            }
            let d_start = self.span_here();
            let key = self.parse_dotted_decl_key()?;
            self.expect_char(':')?;
            let value = self.parse_decl_value_until_line_or_semi(true)?;
            props.push(Decl {
                id: self.alloc_id("decl"),
                name: key,
                value,
                span: self.span_from(d_start),
            });
        }
        Ok(FontDecl {
            id: self.alloc_id("font"),
            is_public,
            name,
            props,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_style_block(&mut self, is_public: bool, start: Span) -> Result<StyleBlock, ParseError> {
        self.skip_ws_and_comments();
        let mut name = None;
        let mut variant_combos = Vec::new();
        let mut pseudo = None;
        let mut global_target = None;
        let mut extends = Vec::new();

        // Optional name if next token is not `variant`, `extends`, `global`, `{`, or a quoted pseudo selector
        if !self.peek_keyword("variant")
            && !self.peek_keyword("extends")
            && !self.peek_keyword("global")
            && !matches!(self.peek(), Some('{' | '"' | '\''))
        {
            name = Some(self.parse_ident()?);
            self.skip_ws_and_comments();
        }

        // Optional `global "<target>"` before `variant` (e.g. `style global "blockquote" variant light { ... }`)
        if self.eat_keyword("global") {
            self.skip_ws_and_comments();
            global_target = Some(self.parse_string()?);
            self.skip_ws_and_comments();
        }

        // Optional pseudo selector before `variant` (e.g. `style "::placeholder" variant dark { ... }`)
        if global_target.is_none() && matches!(self.peek(), Some('"' | '\'')) {
            pseudo = Some(self.parse_string()?);
            self.skip_ws_and_comments();
        }

        // Full DNF variant selector: `style variant a + b, theme.light + hovered, e, f`
        if self.eat_keyword("variant") {
            loop {
                let mut and_group = Vec::new();
                loop {
                    and_group.push(self.parse_ref_path()?.display());
                    self.skip_ws_and_comments();
                    if self.peek() == Some('+') {
                        self.advance();
                        continue;
                    }
                    break;
                }
                variant_combos.push(and_group);
                self.skip_ws_and_comments();
                if self.peek() == Some(',') {
                    self.advance();
                    continue;
                }
                break;
            }
            self.skip_ws_and_comments();
        }

        // Optional `global "<target>"` after `variant` (canonical: `style variant light global "blockquote" { ... }`)
        if global_target.is_none() && pseudo.is_none() && self.eat_keyword("global") {
            self.skip_ws_and_comments();
            global_target = Some(self.parse_string()?);
            self.skip_ws_and_comments();
        }

        // Optional pseudo selector after `variant` (canonical: `style variant dark "::placeholder" { ... }`)
        if global_target.is_none() && pseudo.is_none() && matches!(self.peek(), Some('"' | '\'')) {
            pseudo = Some(self.parse_string()?);
            self.skip_ws_and_comments();
        }

        if self.eat_keyword("extends") {
            loop {
                extends.push(self.parse_ref_path()?);
                self.skip_ws_and_comments();
                if self.peek() == Some(',') {
                    self.advance();
                    continue;
                }
                break;
            }
        }

        let mut declarations = Vec::new();
        let mut nested_styles = Vec::new();
        self.skip_ws_and_comments();
        if self.peek() == Some('{') {
            self.advance();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.is_eof() {
                    return Err(self.err("unterminated `style` block"));
                }
                let d_start = self.span_here();
                // Support nested `style variant ...` / `style "::pseudo"` / `style global "..."` inside named styles
                if self.peek_keyword("style") && !self.peek_is_decl_colon_after("style") {
                    self.eat_keyword("style");
                    nested_styles.push(self.parse_style_block(false, d_start)?);
                    continue;
                }
                let key = self.parse_dotted_decl_key()?;
                self.expect_char(':')?;
                let value = self.parse_decl_value_until_line_or_semi(true)?;
                declarations.push(Decl {
                    id: self.alloc_id("decl"),
                    name: key,
                    value,
                    span: self.span_from(d_start),
                });
            }
        }

        Ok(StyleBlock {
            id: self.alloc_id("style"),
            is_public,
            name,
            variant_combos,
            pseudo,
            global_target,
            extends,
            declarations,
            nested_styles,
            span: self.span_from(start),
        })
    }

    fn peek_is_decl_colon_after(&self, kw: &str) -> bool {
        if !self.peek_keyword(kw) {
            return false;
        }
        let rest = &self.src[self.pos + kw.len()..];
        rest.trim_start_matches([' ', '\t']).starts_with(':')
    }

    fn parse_component(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<ComponentDecl, ParseError> {
        let name = self.parse_ident()?;
        self.skip_ws_and_comments();
        let implements = if self.eat_keyword("implements") {
            Some(self.parse_ref_path()?)
        } else {
            None
        };
        self.expect_char('{')?;
        self.id_scope.push(format!("comp:{name}"));
        let res = (|| {
            let mut comp = ComponentDecl {
                id: self.alloc_id("component"),
                is_public,
                name,
                implements,
                doc,
                scripts: Vec::new(),
                props: Vec::new(),
                signals: Vec::new(),
                namespaces: Vec::new(),
                variants: Vec::new(),
                transitions: Vec::new(),
                blends: Vec::new(),
                render: None,
                span: start,
            };

            loop {
                let member_doc = self.parse_optional_doc_comment()?;
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.is_eof() {
                    return Err(self.err("unterminated `component` block"));
                }
                let m_start = self.span_here();
                if self.eat_keyword("script") {
                    comp.scripts.push(self.parse_script(m_start)?);
                } else if self.eat_keyword("namespace") {
                    comp.namespaces.push(self.parse_prop_namespace(m_start)?);
                } else if self.eat_keyword("prop") {
                    comp.props.push(self.parse_prop(member_doc, m_start)?);
                } else if self.eat_keyword("signal") {
                    comp.signals.push(self.parse_signal(member_doc, m_start)?);
                } else if self.eat_keyword("variant") {
                    comp.variants.push(self.parse_variant(m_start)?);
                } else if self.eat_keyword("transition") {
                    comp.transitions.push(self.parse_transition(m_start)?);
                } else if self.eat_keyword("blend") {
                    comp.blends.push(self.parse_blend(m_start)?);
                } else if self.eat_keyword("render") {
                    comp.render = Some(self.parse_element(member_doc)?);
                } else {
                    return Err(self.err(
                        "expected `script`, `namespace`, `prop`, `signal`, `variant`, `transition`, `blend`, or `render` inside component",
                    ));
                }
            }

            comp.span = self.span_from(start);
            Ok(comp)
        })();
        self.id_scope.pop();
        res
    }

    fn parse_signal(
        &mut self,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<SignalDecl, ParseError> {
        let name = self.parse_ident()?;
        let mut params = Vec::new();
        self.skip_horizontal_ws();
        if self.peek() == Some('(') {
            self.advance();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some(')') {
                    self.advance();
                    break;
                }
                let p_start = self.span_here();
                let pname = self.parse_ident()?;
                self.expect_char(':')?;
                let te = self.parse_type_expr(0)?;
                let param_type = te.format_inline();
                params.push(SignalParam {
                    name: pname,
                    param_type,
                    type_expr: Some(te),
                    span: self.span_from(p_start),
                });
                self.skip_ws_and_comments();
                if self.peek() == Some(',') {
                    self.advance();
                    continue;
                }
                if self.peek() == Some(')') {
                    self.advance();
                    break;
                }
                return Err(self.err("expected `,` or `)` in `signal` parameter list"));
            }
        }
        if self.peek() == Some(';') {
            self.advance();
        }
        Ok(SignalDecl {
            id: self.alloc_id(&format!("signal:{name}")),
            name,
            params,
            doc,
            span: self.span_from(start),
        })
    }

    /// True when the upcoming tokens inside an element body form `on <event> -> <signal>`.
    fn peek_is_signal_forward(&self) -> bool {
        if !self.peek_keyword("on") {
            return false;
        }
        let rest = self.src[self.pos + 2..].trim_start_matches([' ', '\t']);
        let mut chars = rest.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !is_ident_start(first) {
            return false;
        }
        let after_ident = rest.trim_start_matches(is_ident_continue);
        after_ident.trim_start_matches([' ', '\t']).starts_with("->")
    }

    fn parse_signal_forward(&mut self, start: Span) -> Result<SignalForward, ParseError> {
        let event = self.parse_ident()?;
        self.skip_ws_and_comments();
        if !self.peek_str("->") {
            return Err(self.err("expected `->` in signal forwarding directive `on <event> -> <signal>`"));
        }
        self.advance_n(2);
        let target = self.parse_ident()?;
        if self.peek() == Some(';') {
            self.advance();
        }
        Ok(SignalForward {
            event,
            target,
            span: self.span_from(start),
        })
    }

    fn parse_script(&mut self, start: Span) -> Result<ScriptDecl, ParseError> {
        let mut args = Vec::new();
        self.expect_char('(')?;
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(')') {
                self.advance();
                break;
            }
            if args.is_empty() && self.peek() == Some('"') {
                let v = self.parse_arg_expr()?;
                args.push(("src".to_string(), v));
            } else {
                let k = self.parse_decl_key()?;
                self.expect_char(':')?;
                let v = self.parse_arg_expr()?;
                args.push((k, v));
            }
            self.skip_ws_and_comments();
            if self.peek() == Some(',') {
                self.advance();
                continue;
            }
            if self.peek() == Some(')') {
                self.advance();
                break;
            }
            return Err(self.err("expected `,` or `)` in `script(...)`"));
        }
        Ok(ScriptDecl {
            id: self.alloc_id("script"),
            args,
            span: self.span_from(start),
        })
    }

    fn parse_prop_namespace(&mut self, start: Span) -> Result<PropNamespaceDecl, ParseError> {
        let name = self.parse_ident()?;
        self.expect_char('{')?;
        let mut props = Vec::new();
        loop {
            let p_doc = self.parse_optional_doc_comment()?;
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `namespace` block inside component"));
            }
            let p_start = self.span_here();
            if self.eat_keyword("prop") {
                props.push(self.parse_prop(p_doc, p_start)?);
            } else {
                return Err(self.err("expected `prop` inside component `namespace`"));
            }
        }
        Ok(PropNamespaceDecl {
            id: self.alloc_id("propns"),
            name,
            props,
            span: self.span_from(start),
        })
    }

    fn parse_prop(&mut self, doc: Option<DocComment>, start: Span) -> Result<PropDecl, ParseError> {
        let name = self.parse_ident()?;
        self.skip_horizontal_ws();
        let optional = if self.peek() == Some('?') {
            self.advance();
            self.skip_horizontal_ws();
            true
        } else {
            false
        };
        let (prop_type, type_expr) = if self.peek() == Some(':') {
            self.advance();
            let te = self.parse_type_expr(0)?;
            (Some(te.format_inline()), Some(te))
        } else {
            (None, None)
        };
        self.skip_horizontal_ws();
        let default = if self.peek() == Some('=') {
            self.advance();
            let first = self.parse_expr_atom_or_spaced(false)?;
            // Support multi-measurement shorthands like `prop padding: insets = 8px 12px`
            if matches!(first, Expr::Measurement { .. }) {
                let mut parts = vec![first];
                loop {
                    self.skip_horizontal_ws();
                    match self.peek() {
                        Some(c)
                            if c.is_ascii_digit()
                                || (c == '-' && self.peek_digit_after_minus()) =>
                        {
                            parts.push(self.parse_single_expr()?);
                        }
                        _ => break,
                    }
                }
                Some(collapse_spaced(parts))
            } else {
                Some(first)
            }
        } else {
            None
        };
        self.skip_horizontal_ws();
        let mut constraints = Vec::new();
        if self.eat_keyword("where") {
            self.skip_ws_and_comments();
            constraints = self.parse_constraint_block()?;
        } else if self.peek() == Some('{') {
            constraints = self.parse_constraint_block()?;
        } else if self.peek() == Some(';') {
            self.advance();
        }
        Ok(PropDecl {
            id: self.alloc_id("prop"),
            name,
            optional,
            prop_type,
            type_expr,
            default,
            constraints,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_constraint_value(&mut self) -> Result<Expr, ParseError> {
        self.skip_ws_and_comments();
        let mut parts = Vec::new();
        loop {
            self.skip_horizontal_ws();
            match self.peek() {
                None | Some(',' | ';' | '}' | '\n') => break,
                Some('/') if self.peek_str("//") => break,
                Some(_) => parts.push(self.parse_single_expr()?),
            }
        }
        if parts.is_empty() {
            return Err(self.err("expected constraint value"));
        }
        Ok(collapse_spaced(parts))
    }

    fn parse_variant(&mut self, start: Span) -> Result<VariantDecl, ParseError> {
        let name = self.parse_ident()?;
        self.skip_ws_and_comments();
        if self.peek() == Some('=') {
            self.advance();
            let mut states = Vec::new();
            loop {
                states.push(self.parse_ident()?);
                self.skip_ws_and_comments();
                if self.peek() == Some('|') {
                    self.advance();
                    continue;
                }
                break;
            }
            let initial = if self.eat_keyword("default") {
                self.parse_ident()?
            } else {
                states.first().cloned().unwrap_or_default()
            };
            let triggers = if self.eat_keyword("trigger") {
                self.parse_trigger_body()?
            } else {
                Vec::new()
            };
            Ok(VariantDecl {
                id: self.alloc_id("variant"),
                kind: VariantKind::Exclusive {
                    group: name,
                    states,
                    initial,
                    triggers,
                },
                span: self.span_from(start),
            })
        } else {
            let triggers = if self.eat_keyword("trigger") {
                self.parse_trigger_body()?
            } else {
                Vec::new()
            };
            Ok(VariantDecl {
                id: self.alloc_id("variant"),
                kind: VariantKind::Boolean { name, triggers },
                span: self.span_from(start),
            })
        }
    }

    fn parse_transition_endpoint(&mut self) -> Result<String, ParseError> {
        self.skip_ws_and_comments();
        if self.peek() == Some('*') {
            self.advance();
            return Ok("*".to_string());
        }
        let mut s = self.parse_ident()?;
        while self.peek() == Some('.') {
            self.advance();
            s.push('.');
            s.push_str(&self.parse_ident()?);
        }
        Ok(s)
    }

    fn parse_named_transition(
        &mut self,
        is_public: bool,
        doc: Option<DocComment>,
        start: Span,
    ) -> Result<NamedTransitionDecl, ParseError> {
        let name = self.parse_ident()?;
        let mut props = Vec::new();
        self.expect_char('{')?;
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `transition` block"));
            }
            let p_start = self.span_here();
            let key = self.parse_decl_key()?;
            self.expect_char(':')?;
            let val = self.parse_decl_value_until_line_or_semi(false)?;
            props.push(Decl {
                id: self.alloc_id("tprop"),
                name: key,
                value: val,
                span: self.span_from(p_start),
            });
        }
        Ok(NamedTransitionDecl {
            id: self.alloc_id("ntrans"),
            is_public,
            name,
            props,
            doc,
            span: self.span_from(start),
        })
    }

    /// Returns true if the upcoming non-whitespace tokens form a `key: value` declaration
    /// (identifier starting with letter/underscore followed by optional horizontal ws and `:`).
    fn peek_is_decl_key_colon(&self) -> bool {
        let rest = &self.src[self.pos..];
        let mut chars = rest.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !(first.is_ascii_alphabetic() || first == '_') {
            return false;
        }
        let mut idx = first.len_utf8();
        for ch in chars {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                idx += ch.len_utf8();
            } else {
                break;
            }
        }
        let after = rest[idx..].trim_start_matches([' ', '\t']);
        after.starts_with(':')
    }

    fn parse_blend_stop(&mut self, context: &str) -> Result<BlendStopDecl, ParseError> {
        let at = self.parse_single_expr()?;
        self.skip_ws_and_comments();
        if !self.peek_str("->") {
            return Err(self.err(format!("expected `->` in {context}")));
        }
        self.advance_n(2);
        self.skip_ws_and_comments();
        let state = if self.peek() == Some('*') {
            self.advance();
            "*".to_string()
        } else {
            self.parse_ident()?
        };
        self.skip_horizontal_ws();
        let easing = if self.src[self.pos..].starts_with("with")
            && self.src[self.pos + 4..]
                .chars()
                .next()
                .is_some_and(|c| c == ' ' || c == '\t')
        {
            self.advance_n(4);
            self.skip_horizontal_ws();
            Some(self.parse_decl_value_until_line_or_semi(false)?)
        } else {
            None
        };
        self.skip_horizontal_ws();
        if matches!(self.peek(), Some(',' | ';')) {
            self.advance();
        }
        Ok(BlendStopDecl { at, state, easing })
    }

    fn parse_transition(&mut self, start: Span) -> Result<TransitionDecl, ParseError> {
        let from = self.parse_transition_endpoint()?;
        self.skip_ws_and_comments();
        let bidirectional = if self.peek_str("<->") {
            self.advance_n(3);
            true
        } else if self.peek_str("->") {
            self.advance_n(2);
            false
        } else {
            return Err(self.err("expected `->` or `<->` in transition declaration"));
        };
        let to = self.parse_transition_endpoint()?;
        let on_trigger = if self.eat_keyword("on") {
            Some(self.parse_ident()?)
        } else {
            None
        };
        let extends = if self.eat_keyword("extends") {
            Some(self.parse_ref_path()?)
        } else {
            None
        };
        let mut props = Vec::new();
        let mut stops = Vec::new();
        self.skip_ws_and_comments();
        if self.peek() == Some('{') {
            self.advance();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.is_eof() {
                    return Err(self.err("unterminated `transition` block"));
                }
                if self.peek_is_decl_key_colon() {
                    let p_start = self.span_here();
                    let key = self.parse_decl_key()?;
                    self.expect_char(':')?;
                    let val = self.parse_decl_value_until_line_or_semi(false)?;
                    props.push(Decl {
                        id: self.alloc_id("tprop"),
                        name: key,
                        value: val,
                        span: self.span_from(p_start),
                    });
                } else {
                    stops.push(self.parse_blend_stop("transition waypoint stop")?);
                }
            }
        }
        Ok(TransitionDecl {
            id: self.alloc_id("transition"),
            from,
            to,
            bidirectional,
            on_trigger,
            extends,
            props,
            stops,
            span: self.span_from(start),
        })
    }

    fn parse_blend(&mut self, start: Span) -> Result<BlendDecl, ParseError> {
        let driver = self.parse_ref_path()?.display();
        self.skip_ws_and_comments();
        let name = if self.peek() != Some('{') {
            Some(self.parse_ident()?)
        } else {
            None
        };
        self.expect_char('{')?;
        let mut props = Vec::new();
        let mut stops = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            if self.is_eof() {
                return Err(self.err("unterminated `blend` block"));
            }
            if self.peek_is_decl_key_colon() {
                let p_start = self.span_here();
                let key = self.parse_decl_key()?;
                self.expect_char(':')?;
                let val = self.parse_decl_value_until_line_or_semi(false)?;
                props.push(Decl {
                    id: self.alloc_id("bprop"),
                    name: key,
                    value: val,
                    span: self.span_from(p_start),
                });
                continue;
            }
            stops.push(self.parse_blend_stop("blend stop")?);
        }
        Ok(BlendDecl {
            id: self.alloc_id("blend"),
            driver,
            name,
            props,
            stops,
            span: self.span_from(start),
        })
    }

    fn parse_element(&mut self, doc: Option<DocComment>) -> Result<ElementNode, ParseError> {
        self.with_depth(|this| this.parse_element_inner(doc))
    }

    fn parse_element_inner(&mut self, doc: Option<DocComment>) -> Result<ElementNode, ParseError> {
        self.skip_ws_and_comments();
        let start = self.span_here();
        let (namespace, tag) = if self.peek() == Some('`') {
            self.advance();
            let escaped = self.parse_decl_key()?;
            self.expect_char('`')?;
            (None, escaped)
        } else {
            let first = self.parse_decl_key()?;
            if self.peek() == Some('.') {
                self.advance();
                (Some(first), self.parse_decl_key()?)
            } else {
                (None, first)
            }
        };

        let mut extends = None;
        let mut args = Vec::new();
        let mut name = None;

        // Classic Paperclip node naming right after tag: `div body`, `Pass main(...)`, `Scene act1(...)`
        self.skip_horizontal_ws();
        if self.peek().is_some_and(is_ident_start)
            && !self.peek_keyword("extends")
            && !self.peek_keyword("as")
        {
            name = Some(self.parse_ident()?);
        }

        // Optional `extends BaseScene`
        if self.eat_keyword("extends") {
            extends = Some(self.parse_ident()?);
        }

        // Optional `(k: v, ...)`
        self.skip_ws_and_comments();
        if self.peek() == Some('(') {
            self.advance();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some(')') {
                    self.advance();
                    break;
                }
                let k = self.parse_dotted_decl_key()?;
                self.expect_char(':')?;
                let v = self.parse_arg_expr()?;
                args.push((k, v));
                self.skip_ws_and_comments();
                if self.peek() == Some(',') {
                    self.advance();
                    continue;
                }
                if self.peek() == Some(')') {
                    self.advance();
                    break;
                }
                return Err(self.err("expected `,` or `)` in element arguments"));
            }
        }

        // Optional `extends BaseScene` after args too (in case `Scene(name: "...") extends Base`)
        if extends.is_none() && self.eat_keyword("extends") {
            extends = Some(self.parse_ident()?);
        }

        // Backwards-compatible `as elemName`
        if name.is_none() && self.eat_keyword("as") {
            name = Some(self.parse_ident()?);
        }

        // Allocate a path-scoped stable element ID keyed by authored name (or tag) so
        // inserting/removing sibling elements above never shifts downstream IDs, class hashes,
        // or spatially anchored canvas comment pins.
        let el_key = match (&namespace, &name) {
            (Some(ns), Some(n)) => format!("el:{ns}.{tag}#{n}"),
            (None, Some(n)) => format!("el:{tag}#{n}"),
            (Some(ns), None) => format!("el:{ns}.{tag}"),
            (None, None) => format!("el:{tag}"),
        };
        let el_id = self.alloc_id(&el_key);
        self.id_scope.push(el_id.clone());

        let mut styles = Vec::new();
        let mut signals = Vec::new();
        let mut overrides = Vec::new();
        let mut children = Vec::new();

        self.skip_ws_and_comments();
        let body_res: Result<(), ParseError> = if self.peek() == Some('{') {
            self.advance();
            loop {
                let child_doc = match self.parse_optional_doc_comment() {
                    Ok(d) => d,
                    Err(e) => {
                        self.id_scope.pop();
                        return Err(e);
                    }
                };
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.is_eof() {
                    self.id_scope.pop();
                    return Err(self.err(format!("unterminated element `{tag}`")));
                }
                let c_start = self.span_here();
                let step = if self.eat_keyword("style") {
                    self.parse_style_block(false, c_start).map(|s| styles.push(s))
                } else if self.peek_is_signal_forward() && self.eat_keyword("on") {
                    self.parse_signal_forward(c_start).map(|s| signals.push(s))
                } else if self.eat_keyword("override") {
                    self.parse_override(c_start).map(|o| overrides.push(o))
                } else if self.eat_keyword("slot") {
                    self.parse_slot(c_start).map(|s| children.push(s))
                } else if self.eat_keyword("insert") {
                    self.parse_insert(c_start).map(|i| children.push(i))
                } else if self.eat_keyword("omit") {
                    self.parse_ident().map(|target| {
                        let omit_id = self.alloc_id(&format!("omit:{target}"));
                        children.push(ChildNode::Element(ElementNode {
                            id: omit_id,
                            namespace: None,
                            tag: "Remove".to_string(),
                            name: None,
                            extends: None,
                            args: vec![("id".to_string(), Expr::Str(target))],
                            styles: Vec::new(),
                            signals: Vec::new(),
                            overrides: Vec::new(),
                            children: Vec::new(),
                            doc: None,
                            span: self.span_from(c_start),
                        }));
                    })
                } else if !self.peek_is_text_element() && self.eat_keyword("text") {
                    self.parse_text(c_start).map(|t| children.push(t))
                } else {
                    self.parse_element(child_doc)
                        .map(|el| children.push(ChildNode::Element(el)))
                };
                if let Err(e) = step {
                    self.id_scope.pop();
                    return Err(e);
                }
            }
            Ok(())
        } else {
            Ok(())
        };
        self.id_scope.pop();
        body_res?;

        Ok(ElementNode {
            id: el_id,
            namespace,
            tag,
            name,
            extends,
            args,
            styles,
            signals,
            overrides,
            children,
            doc,
            span: self.span_from(start),
        })
    }

    fn parse_override(&mut self, start: Span) -> Result<OverrideNode, ParseError> {
        let mut path = vec![self.parse_ident()?];
        while self.peek() == Some('.') {
            self.advance();
            path.push(self.parse_ident()?);
        }
        self.expect_char('{')?;
        let mut styles = Vec::new();
        let mut attrs = Vec::new();
        let mut variants = Vec::new();
        let mut text = None;
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            let s_start = self.span_here();
            if self.eat_keyword("style") {
                styles.push(self.parse_style_block(false, s_start)?);
            } else if self.eat_keyword("variant") {
                variants.push(self.parse_ident()?);
            } else if self.eat_keyword("text") {
                text = Some(self.parse_single_expr()?);
            } else {
                let k = self.parse_dotted_decl_key()?;
                self.expect_char(':')?;
                let v = self.parse_constraint_value()?;
                attrs.push((k, v));
                self.skip_horizontal_ws();
                if matches!(self.peek(), Some(',' | ';')) {
                    self.advance();
                }
            }
        }
        Ok(OverrideNode {
            id: self.alloc_id("override"),
            path,
            styles,
            attrs,
            variants,
            text,
            span: self.span_from(start),
        })
    }

    fn parse_slot(&mut self, start: Span) -> Result<ChildNode, ParseError> {
        let name = self.parse_ident()?;
        let mut styles = Vec::new();
        let mut children = Vec::new();
        self.skip_ws_and_comments();
        if self.peek() == Some('{') {
            self.advance();
            loop {
                let child_doc = self.parse_optional_doc_comment()?;
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                let c_start = self.span_here();
                if self.eat_keyword("style") {
                    styles.push(self.parse_style_block(false, c_start)?);
                } else if self.eat_keyword("slot") {
                    children.push(self.parse_slot(c_start)?);
                } else if self.eat_keyword("insert") {
                    children.push(self.parse_insert(c_start)?);
                } else if !self.peek_is_text_element() && self.eat_keyword("text") {
                    children.push(self.parse_text(c_start)?);
                } else {
                    children.push(ChildNode::Element(self.parse_element(child_doc)?));
                }
            }
        }
        Ok(ChildNode::Slot {
            id: self.alloc_id("slot"),
            name,
            styles,
            children,
            span: self.span_from(start),
        })
    }

    fn parse_insert(&mut self, start: Span) -> Result<ChildNode, ParseError> {
        let name = self.parse_ident()?;
        self.expect_char('{')?;
        let children = self.parse_child_list()?;
        Ok(ChildNode::Insert {
            id: self.alloc_id("insert"),
            name,
            children,
            span: self.span_from(start),
        })
    }

    fn parse_child_list(&mut self) -> Result<Vec<ChildNode>, ParseError> {
        let mut children = Vec::new();
        loop {
            let child_doc = self.parse_optional_doc_comment()?;
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                self.advance();
                break;
            }
            let c_start = self.span_here();
            if self.eat_keyword("slot") {
                children.push(self.parse_slot(c_start)?);
            } else if self.eat_keyword("insert") {
                children.push(self.parse_insert(c_start)?);
            } else if !self.peek_is_text_element() && self.eat_keyword("text") {
                children.push(self.parse_text(c_start)?);
            } else {
                children.push(ChildNode::Element(self.parse_element(child_doc)?));
            }
        }
        Ok(children)
    }

    /// Returns `true` when `text` at the cursor starts an element (such as SVG `<text>`)
    /// rather than a Paperclip `ChildNode::Text`: `text(x: "4", y: "8") { ... }` or `text { ... }`.
    fn peek_is_text_element(&self) -> bool {
        if !self.peek_keyword("text") {
            return false;
        }
        let rest = &self.src[self.pos + "text".len()..];
        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        trimmed.starts_with('(') || trimmed.starts_with('{')
    }

    fn parse_text(&mut self, start: Span) -> Result<ChildNode, ParseError> {
        let first = self.parse_single_expr()?;
        self.skip_horizontal_ws();
        // Support `text kicker "Hello"` (named text literal) alongside `text title` and `text subtitle as kicker`
        let (name, value) = if let Expr::Keyword(ref maybe_name) = first {
            if matches!(self.peek(), Some('"' | '\'')) {
                (Some(maybe_name.clone()), Expr::Str(self.parse_string()?))
            } else if self.eat_keyword("as") {
                (Some(self.parse_ident()?), first)
            } else {
                (None, first)
            }
        } else if self.eat_keyword("as") {
            (Some(self.parse_ident()?), first)
        } else {
            (None, first)
        };
        let mut styles = Vec::new();
        self.skip_ws_and_comments();
        if self.peek() == Some('{') {
            self.advance();
            loop {
                self.skip_ws_and_comments();
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                let s_start = self.span_here();
                if self.eat_keyword("style") {
                    styles.push(self.parse_style_block(false, s_start)?);
                } else {
                    return Err(self.err("expected `style` inside `text` block"));
                }
            }
        }
        Ok(ChildNode::Text {
            id: self.alloc_id("text"),
            name,
            value,
            styles,
            span: self.span_from(start),
        })
    }

    /// Parse a declaration value until `;`, newline (unless inside brackets/parens/braces), or `}`.
    /// Complex expression literals like `[line-name] 240px [main] 1fr` or `calc(...)`
    /// are preserved faithfully as [`Expr::Raw`] while ordinary typed values (`[a, b]`,
    /// `{ k: v }`, `var(...)`, measurements, hex colors, spaced/comma lists) parse into structured AST.
    fn parse_decl_value_until_line_or_semi(&mut self, css_mode: bool) -> Result<Expr, ParseError> {
        self.skip_horizontal_ws();
        if css_mode && self.looks_like_raw_css_value() {
            let raw = self.capture_raw_css_value();
            return Ok(Expr::Raw(raw));
        }

        let mut comma_parts: Vec<Expr> = Vec::new();
        let mut current_spaced: Vec<Expr> = Vec::new();

        loop {
            self.skip_horizontal_ws();
            match self.peek() {
                None | Some('\n') | Some('}') => break,
                Some(';') => {
                    self.advance();
                    break;
                }
                Some('/') if self.peek_str("//") => {
                    while let Some(c) = self.advance() {
                        if c == '\n' {
                            break;
                        }
                    }
                    break;
                }
                Some(',') => {
                    self.advance();
                    if !current_spaced.is_empty() {
                        comma_parts.push(collapse_spaced(std::mem::take(&mut current_spaced)));
                    }
                    // Comma may continue onto next line
                    self.skip_ws_and_comments();
                }
                Some(_) => {
                    current_spaced.push(self.parse_single_expr()?);
                }
            }
        }

        if !current_spaced.is_empty() {
            comma_parts.push(collapse_spaced(current_spaced));
        }
        if comma_parts.is_empty() {
            return Err(self.err("expected declaration value"));
        }
        if comma_parts.len() == 1 {
            Ok(comma_parts.into_iter().next().unwrap())
        } else {
            Ok(Expr::Comma(comma_parts))
        }
    }

    /// Detect CSS expressions whose syntax conflicts with typed lists or arithmetic:
    /// - CSS Grid line names: `[sidebar] 240px [main] 1fr`
    /// - `calc(...)`, `min(...)`, `max(...)`, `clamp(...)` with inline arithmetic operators
    fn looks_like_raw_css_value(&self) -> bool {
        let line_slice = self.peek_rest_of_decl_line();
        let trimmed = line_slice.trim();
        if trimmed.starts_with('{') {
            return false;
        }
        if trimmed.contains("calc(") {
            return true;
        }
        // CSS Grid line-name pattern: `[ident]` followed by whitespace and another track token
        if let Some(open) = trimmed.find('[') {
            if let Some(close_rel) = trimmed[open + 1..].find(']') {
                let inside = trimmed[open + 1..open + 1 + close_rel].trim();
                let after = trimmed[open + 1 + close_rel + 1..].trim();
                // Single or space-separated CSS ident(s) with no commas/quotes/numbers-only,
                // followed by more track tokens on the same declaration line
                if !after.is_empty()
                    && !inside.contains(',')
                    && !inside.contains('"')
                    && !inside.contains('\'')
                    && !inside.is_empty()
                    && inside
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
                    && inside
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '-')
                {
                    return true;
                }
            }
        }
        false
    }

    fn peek_rest_of_decl_line(&self) -> &'a str {
        let rest = &self.src[self.pos..];
        let mut depth_paren = 0usize;
        let mut depth_bracket = 0usize;
        let mut depth_brace = 0usize;
        for (idx, ch) in rest.char_indices() {
            match ch {
                '(' => depth_paren += 1,
                ')' => depth_paren = depth_paren.saturating_sub(1),
                '[' => depth_bracket += 1,
                ']' => depth_bracket = depth_bracket.saturating_sub(1),
                '{' => depth_brace += 1,
                '}' if depth_brace == 0 => return &rest[..idx],
                '}' => depth_brace = depth_brace.saturating_sub(1),
                ';' | '\n' if depth_paren == 0 && depth_bracket == 0 && depth_brace == 0 => {
                    return &rest[..idx];
                }
                '/' if rest[idx..].starts_with("//")
                    && depth_paren == 0
                    && depth_bracket == 0
                    && depth_brace == 0 =>
                {
                    return &rest[..idx];
                }
                _ => {}
            }
        }
        rest
    }

    fn capture_raw_css_value(&mut self) -> String {
        let slice = self.peek_rest_of_decl_line();
        let raw = slice.trim().to_string();
        self.advance_n(slice.chars().count());
        if self.peek() == Some(';') {
            self.advance();
        }
        raw
    }

    fn parse_expr_atom_or_spaced(&mut self, _allow_comma: bool) -> Result<Expr, ParseError> {
        self.skip_ws_and_comments();
        self.parse_single_expr()
    }

    fn parse_arg_expr(&mut self) -> Result<Expr, ParseError> {
        self.skip_ws_and_comments();
        let mut parts = Vec::new();
        loop {
            self.skip_horizontal_ws();
            match self.peek() {
                None | Some(',') | Some(')') | Some('\n') | Some('}') => break,
                Some(_) => parts.push(self.parse_single_expr()?),
            }
        }
        if parts.is_empty() {
            return Err(self.err("expected expression"));
        }
        Ok(collapse_spaced(parts))
    }

    fn parse_single_expr(&mut self) -> Result<Expr, ParseError> {
        self.skip_ws_and_comments();
        let expr = match self.peek() {
            Some('"' | '\'') => Ok(Expr::Str(self.parse_string()?)),
            Some('#') => self.parse_hex_color(),
            Some('[') => self.parse_list(),
            Some('{') => self.parse_map(),
            Some(c)
                if c.is_ascii_digit()
                    || (c == '.' && self.peek_digit_after_dot())
                    || (c == '-' && self.peek_digit_after_minus()) =>
            {
                self.parse_number_or_measurement()
            }
            Some('/') if !self.peek_str("//") && !self.peek_str("/*") => {
                self.advance();
                Ok(Expr::Keyword("/".to_string()))
            }
            Some(c) if is_decl_key_start(c) => self.parse_word_or_call_or_ref(),
            Some(c) => Err(self.err(format!("unexpected character `{c}` in expression"))),
            None => Err(self.err("unexpected end of file in expression")),
        }?;
        if self.peek_str("..") {
            self.advance_n(2);
            let max = self.parse_single_expr()?;
            return Ok(Expr::Range {
                min: Box::new(expr),
                max: Box::new(max),
            });
        }
        Ok(expr)
    }

    fn peek_digit_after_dot(&self) -> bool {
        let mut chars = self.src[self.pos..].chars();
        chars.next(); // '.'
        matches!(chars.next(), Some(c) if c.is_ascii_digit())
    }

    fn peek_digit_after_minus(&self) -> bool {
        let mut chars = self.src[self.pos..].chars();
        chars.next(); // '-'
        match chars.next() {
            Some(c) if c.is_ascii_digit() => true,
            Some('.') => matches!(chars.next(), Some(d) if d.is_ascii_digit()),
            _ => false,
        }
    }

    fn parse_hex_color(&mut self) -> Result<Expr, ParseError> {
        let start = self.pos;
        self.advance(); // '#'
        while let Some(c) = self.peek() {
            if c.is_ascii_hexdigit() {
                self.advance();
            } else {
                break;
            }
        }
        Ok(Expr::HexColor(self.src[start..self.pos].to_string()))
    }

    fn parse_number_or_measurement(&mut self) -> Result<Expr, ParseError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.advance();
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.advance();
            } else {
                break;
            }
        }
        if self.peek() == Some('.') {
            let mut chars = self.src[self.pos + 1..].chars();
            if matches!(chars.next(), Some(c) if c.is_ascii_digit()) {
                self.advance();
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
        }
        let num_str = &self.src[start..self.pos];
        let value: f64 = num_str
            .parse()
            .map_err(|_| self.err(format!("invalid number `{num_str}`")))?;

        // Optional unit (`px`, `%`, `s`, `ms`, `deg`, `rem`, `em`, `vh`, `vw`, `fr`, etc.)
        let unit_start = self.pos;
        if self.peek() == Some('%') {
            self.advance();
        } else {
            while let Some(c) = self.peek() {
                if c.is_ascii_alphabetic() {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        if self.pos > unit_start {
            Ok(Expr::Measurement {
                value,
                unit: self.src[unit_start..self.pos].to_string(),
            })
        } else {
            Ok(Expr::Number(value))
        }
    }

    fn parse_list(&mut self) -> Result<Expr, ParseError> {
        self.with_depth(|this| {
            this.expect_char('[')?;
            let mut items = Vec::new();
            loop {
                this.skip_ws_and_comments();
                if this.peek() == Some(']') {
                    this.advance();
                    break;
                }
                items.push(this.parse_single_expr()?);
                this.skip_ws_and_comments();
                if this.peek() == Some(',') {
                    this.advance();
                    continue;
                }
                if this.peek() == Some(']') {
                    this.advance();
                    break;
                }
                return Err(this.err("expected `,` or `]` in list"));
            }
            Ok(Expr::List(items))
        })
    }

    fn parse_map(&mut self) -> Result<Expr, ParseError> {
        self.with_depth(|this| {
            this.expect_char('{')?;
            let mut entries = Vec::new();
            loop {
                this.skip_ws_and_comments();
                if this.peek() == Some('}') {
                    this.advance();
                    break;
                }
                let key = match this.peek() {
                    Some('"' | '\'') => this.parse_string()?,
                    _ => this.parse_decl_key()?,
                };
                this.expect_char(':')?;
                let val = this.parse_single_expr()?;
                entries.push((key, val));
                this.skip_ws_and_comments();
                if matches!(this.peek(), Some(',' | ';')) {
                    this.advance();
                }
            }
            Ok(Expr::Map(entries))
        })
    }

    fn parse_word_or_call_or_ref(&mut self) -> Result<Expr, ParseError> {
        let word = self.parse_decl_key()?;

        // Check for function call `word(...)`
        if self.peek() == Some('(') {
            self.advance();
            if word == "var" {
                let path = self.parse_ref_path()?;
                self.expect_char(')')?;
                return Ok(Expr::Var(path));
            }
            if word == "calc" {
                let mut inner = String::new();
                let mut depth = 1usize;
                while let Some(ch) = self.advance() {
                    if ch == '(' {
                        depth += 1;
                        inner.push(ch);
                    } else if ch == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        inner.push(ch);
                    } else {
                        inner.push(ch);
                    }
                }
                return Ok(Expr::Raw(format!("calc({})", inner.trim())));
            }
            let args = self.with_depth(|this| this.parse_call_args())?;
            return Ok(Expr::FunctionCall { name: word, args });
        }

        // Check for dotted reference `ns.name` or `pass.out`
        if self.peek() == Some('.') {
            let mut segments = vec![word];
            while self.peek() == Some('.') {
                self.advance();
                segments.push(self.parse_decl_key()?);
            }
            return Ok(Expr::Reference(RefPath { segments }));
        }

        match word.as_str() {
            "true" => Ok(Expr::Bool(true)),
            "false" => Ok(Expr::Bool(false)),
            _ => Ok(Expr::Keyword(word)),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<CallArg>, ParseError> {
        let mut args = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(')') {
                self.advance();
                break;
            }
            // Check for named arg `ident:`
            let checkpoint = (self.pos, self.line, self.col);
            let mut named: Option<String> = None;
            if let Some(c) = self.peek() {
                if is_ident_start(c) {
                    if let Ok(candidate) = self.parse_ident() {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(':') {
                            self.advance();
                            named = Some(candidate);
                        } else {
                            self.pos = checkpoint.0;
                            self.line = checkpoint.1;
                            self.col = checkpoint.2;
                        }
                    }
                }
            }
            let value = self.parse_arg_expr()?;
            args.push(CallArg { name: named, value });
            self.skip_ws_and_comments();
            if self.peek() == Some(',') {
                self.advance();
                continue;
            }
            if self.peek() == Some(')') {
                self.advance();
                break;
            }
            return Err(self.err("expected `,` or `)` in function arguments"));
        }
        Ok(args)
    }
}

fn collapse_spaced(mut items: Vec<Expr>) -> Expr {
    if items.len() == 1 {
        items.pop().unwrap()
    } else {
        Expr::Spaced(items)
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$'
}

fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

fn is_decl_key_start(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '_' | '-' | '$')
}

fn is_decl_key_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// Find the byte offset of the first inline `@ident` doc annotation on `line`
/// (at index 0 or preceded by ASCII whitespace, outside backtick spans, and
/// followed by an ASCII alphabetic character so emails like `a@b.com` stay prose).
fn find_docco_annotation_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut in_backticks = false;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'`' {
            in_backticks = !in_backticks;
            continue;
        }
        if !in_backticks && b == b'@' {
            let boundary_before = i == 0 || bytes[i - 1].is_ascii_whitespace();
            let alpha_after = bytes.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic());
            if boundary_before && alpha_after {
                return Some(i);
            }
        }
    }
    None
}

/// Parse the body of a `/** ... */` doc comment into prose text + structured `@annotations`.
fn parse_docco_body(raw: &str) -> Result<DocComment, ParseError> {
    let mut text_lines = Vec::new();
    let mut annotations = Vec::new();

    for line in raw.lines() {
        let mut trimmed = line.trim();
        if let Some(stripped) = trimmed.strip_prefix('*') {
            trimmed = stripped.trim();
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some(ann_start) = find_docco_annotation_start(trimmed) {
            let prose = trimmed[..ann_start].trim();
            if !prose.is_empty() {
                text_lines.push(prose.to_string());
            }
            // Support one or more `@name` / `@name(...)` annotations on the same line
            let mut p = Parser::new(&trimmed[ann_start..], "<docco>");
            while !p.is_eof() {
                p.skip_ws_and_comments();
                if p.peek() != Some('@') {
                    break;
                }
                p.advance();
                let name = p.parse_ident()?;
                p.skip_horizontal_ws();
                let args = if p.peek() == Some('(') {
                    p.advance();
                    p.parse_call_args()?
                } else {
                    Vec::new()
                };
                annotations.push(DocAnnotation { name, args });
            }
        } else {
            text_lines.push(trimmed.to_string());
        }
    }

    Ok(DocComment {
        text: text_lines.join("\n"),
        annotations,
    })
}

#[cfg(test)]
mod stable_id_tests {
    use super::*;

    #[test]
    fn inserting_tokens_or_sibling_components_above_never_shifts_component_ids() {
        let base = r#"
target html

public component Card {
  render div {
    text "Hello"
  }
}
"#;
        let with_additions = r##"
target html

public token bg "#111111"
public token fg "#eeeeee"

public component Header {
  render div {
    span { text "Top" }
  }
}

public component Card {
  render div {
    text "Hello"
  }
}
"##;
        let d1 = parse_document(base, "ui.pc").unwrap();
        let d2 = parse_document(with_additions, "ui.pc").unwrap();
        let c1 = d1.components.iter().find(|c| c.name == "Card").unwrap();
        let c2 = d2.components.iter().find(|c| c.name == "Card").unwrap();
        assert_eq!(c1.id, c2.id);
        assert_eq!(c1.render.as_ref().unwrap().id, c2.render.as_ref().unwrap().id);
    }

    #[test]
    fn inserting_sibling_above_named_element_never_shifts_its_or_child_ids() {
        let before = r#"
target html
public component Panel {
  render div root {
    div header {
      span title { text "Inspector" }
    }
    div body {
      button applyBtn { text "Apply" }
    }
  }
}
"#;
        let after = r#"
target html
public component Panel {
  render div root {
    div banner { text "New Notice" }
    div header {
      span title { text "Inspector" }
    }
    div body {
      button applyBtn { text "Apply" }
    }
  }
}
"#;
        let d1 = parse_document(before, "panel.pc").unwrap();
        let d2 = parse_document(after, "panel.pc").unwrap();
        let r1 = d1.components[0].render.as_ref().unwrap();
        let r2 = d2.components[0].render.as_ref().unwrap();
        assert_eq!(r1.id, r2.id);

        let find_named = |el: &ElementNode, target: &str| -> String {
            fn walk(node: &ElementNode, target: &str) -> Option<String> {
                if node.name.as_deref() == Some(target) {
                    return Some(node.id.clone());
                }
                for ch in &node.children {
                    if let ChildNode::Element(sub) = ch {
                        if let Some(found) = walk(sub, target) {
                            return Some(found);
                        }
                    }
                }
                None
            }
            walk(el, target).expect(target)
        };

        assert_eq!(find_named(r1, "header"), find_named(r2, "header"));
        assert_eq!(find_named(r1, "title"), find_named(r2, "title"));
        assert_eq!(find_named(r1, "body"), find_named(r2, "body"));
        assert_eq!(find_named(r1, "applyBtn"), find_named(r2, "applyBtn"));
    }

    #[test]
    fn parses_formats_and_validates_component_signals_and_forwarding() {
        let src = r#"
target html

public component SearchField {
  prop value: string = ""
  signal changed(value: string)
  signal committed(value: string)
  signal cleared

  render div {
    input (type: "text", value: value) {
      on input -> changed
      on commit -> committed
    }
    button (type: "button") {
      on press -> cleared
      text "×"
    }
  }
}
"#;
        let doc = parse_document(src, "search.pc").expect("parse signal component");
        let comp = &doc.components[0];
        assert_eq!(comp.signals.len(), 3);
        assert_eq!(comp.signals[0].name, "changed");
        assert_eq!(comp.signals[0].params.len(), 1);
        assert_eq!(comp.signals[0].params[0].name, "value");
        assert_eq!(comp.signals[0].params[0].param_type, "string");
        assert_eq!(comp.signals[2].name, "cleared");
        assert!(comp.signals[2].params.is_empty());

        let root = comp.render.as_ref().unwrap();
        let ChildNode::Element(inp) = &root.children[0] else {
            panic!("expected input element");
        };
        assert_eq!(inp.signals.len(), 2);
        assert_eq!(inp.signals[0].event, "input");
        assert_eq!(inp.signals[0].target, "changed");
        assert_eq!(inp.signals[1].event, "commit");
        assert_eq!(inp.signals[1].target, "committed");

        // Round-trip via serializer preserves signals & forwarding losslessly
        let formatted = crate::serialize::serialize_document(&doc);
        assert!(formatted.contains("signal changed(value: string)"), "{formatted}");
        assert!(formatted.contains("signal cleared"), "{formatted}");
        assert!(formatted.contains("on input -> changed"), "{formatted}");
        assert!(formatted.contains("on press -> cleared"), "{formatted}");
        let reparsed = parse_document(&formatted, "search.pc").expect("reparse formatted");
        assert_eq!(reparsed.components[0].signals.len(), 3);

        // Typechecker rejects forwarding to an undeclared signal!
        let bad = r#"
target html
public component Broken {
  render button (type: "button") {
    on press -> nonexistent
    text "Boom"
  }
}
"#;
        let mut loader = crate::semantic::MemoryFileLoader::default();
        loader.files.insert("bad.pc".to_string(), bad.to_string());
        let graph = crate::semantic::PcGraph::load("bad.pc", &loader).expect("load");
        let mut reg = crate::schema::TargetSchemaRegistry::default();
        reg.register(crate::schema::TargetSchema {
            id: "html".to_string(),
            ..Default::default()
        });
        let diags = crate::schema::validate_graph(&graph, &reg);
        assert!(
            diags.iter().any(|d| d.code == "pc.unknown_signal"),
            "expected pc.unknown_signal diagnostic, got: {diags:?}"
        );
    }
}
