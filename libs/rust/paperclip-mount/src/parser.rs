//! Zero-dependency recursive-descent parser for `.pcm` (Paperclip Mount) v1 files.

use std::collections::BTreeSet;

use crate::ast::{
    EachBody, ImportDecl, MatchArm, MatchMountArm, MountDecl, MountItem, PcmFile, SignalArg,
    SignalArgValue, Span, SubMountDecl,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "pcm parse error at line {}, col {}: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokKind {
    Ident(String),
    Str(String),
    Int(i64),
    LBrace,
    RBrace,
    LParen,
    RParen,
    Comma,
    Colon,
    Dot,
    Star,
    Pipe,
    LeftArrow,  // <-
    RightArrow, // ->
    FatArrow,   // =>
    Bang,
    Eof,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: TokKind,
    span: Span,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, ParseError> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut out = Vec::new();

    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = Span { line, col };
            i += 2;
            col += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    col += 2;
                    closed = true;
                    break;
                }
                if bytes[i] == b'\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(ParseError {
                    message: "unterminated block comment".into(),
                    span: start,
                });
            }
            continue;
        }

        let span = Span { line, col };
        match b {
            b'{' => {
                out.push(Tok {
                    kind: TokKind::LBrace,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'}' => {
                out.push(Tok {
                    kind: TokKind::RBrace,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'(' => {
                out.push(Tok {
                    kind: TokKind::LParen,
                    span,
                });
                i += 1;
                col += 1;
            }
            b')' => {
                out.push(Tok {
                    kind: TokKind::RParen,
                    span,
                });
                i += 1;
                col += 1;
            }
            b',' => {
                out.push(Tok {
                    kind: TokKind::Comma,
                    span,
                });
                i += 1;
                col += 1;
            }
            b':' => {
                out.push(Tok {
                    kind: TokKind::Colon,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'.' => {
                out.push(Tok {
                    kind: TokKind::Dot,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'*' => {
                out.push(Tok {
                    kind: TokKind::Star,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'|' => {
                out.push(Tok {
                    kind: TokKind::Pipe,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'!' => {
                out.push(Tok {
                    kind: TokKind::Bang,
                    span,
                });
                i += 1;
                col += 1;
            }
            b'<' if i + 1 < bytes.len() && bytes[i + 1] == b'-' => {
                out.push(Tok {
                    kind: TokKind::LeftArrow,
                    span,
                });
                i += 2;
                col += 2;
            }
            b'-' if i + 1 < bytes.len() && bytes[i + 1] == b'>' => {
                out.push(Tok {
                    kind: TokKind::RightArrow,
                    span,
                });
                i += 2;
                col += 2;
            }
            b'=' if i + 1 < bytes.len() && bytes[i + 1] == b'>' => {
                out.push(Tok {
                    kind: TokKind::FatArrow,
                    span,
                });
                i += 2;
                col += 2;
            }
            b'"' => {
                i += 1;
                col += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    let rest = &src[i..];
                    let ch = rest.chars().next().unwrap();
                    if ch == '\\' {
                        let esc_span = Span { line, col };
                        i += 1;
                        col += 1;
                        let Some(next) = src[i..].chars().next() else {
                            return Err(ParseError {
                                message: "unterminated escape sequence in string literal".into(),
                                span: esc_span,
                            });
                        };
                        match next {
                            '"' => s.push('"'),
                            '\\' => s.push('\\'),
                            'n' => s.push('\n'),
                            'r' => s.push('\r'),
                            't' => s.push('\t'),
                            other => {
                                return Err(ParseError {
                                    message: format!("invalid escape sequence '\\{other}'"),
                                    span: esc_span,
                                });
                            }
                        }
                        i += next.len_utf8();
                        col += 1;
                        continue;
                    }
                    if ch == '"' {
                        i += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    if ch == '\n' {
                        return Err(ParseError {
                            message: "unterminated string literal".into(),
                            span,
                        });
                    }
                    s.push(ch);
                    i += ch.len_utf8();
                    col += 1;
                }
                if !closed {
                    return Err(ParseError {
                        message: "unterminated string literal".into(),
                        span,
                    });
                }
                out.push(Tok {
                    kind: TokKind::Str(s),
                    span,
                });
            }
            b'0'..=b'9' | b'-'
                if b.is_ascii_digit()
                    || (b == b'-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()) =>
            {
                let start = i;
                if b == b'-' {
                    i += 1;
                    col += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                    col += 1;
                }
                let val: i64 = src[start..i].parse().map_err(|e| ParseError {
                    message: format!("invalid integer literal: {e}"),
                    span,
                })?;
                if !(-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&val) {
                    return Err(ParseError {
                        message: format!(
                            "integer literal '{val}' exceeds JS safe integer range (±9007199254740991)"
                        ),
                        span,
                    });
                }
                out.push(Tok {
                    kind: TokKind::Int(val),
                    span,
                });
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                // Strictly target-safe identifiers (`[A-Za-z_][A-Za-z0-9_]*` — no hyphens).
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                out.push(Tok {
                    kind: TokKind::Ident(src[start..i].to_string()),
                    span,
                });
            }
            other => {
                return Err(ParseError {
                    message: format!("unexpected character '{}'", other as char),
                    span,
                });
            }
        }
    }

    out.push(Tok {
        kind: TokKind::Eof,
        span: Span { line, col },
    });
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn peek_next(&self) -> &Tok {
        &self.toks[(self.pos + 1).min(self.toks.len() - 1)]
    }

    fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn expect_ident(&mut self, what: &str) -> Result<(String, Span), ParseError> {
        let t = self.bump();
        match t.kind {
            TokKind::Ident(s) => Ok((s, t.span)),
            _ => Err(ParseError {
                message: format!("expected {what}, got {:?}", t.kind),
                span: t.span,
            }),
        }
    }

    fn expect_kw(&mut self, kw: &str) -> Result<Span, ParseError> {
        let (s, span) = self.expect_ident(kw)?;
        if s == kw {
            Ok(span)
        } else {
            Err(ParseError {
                message: format!("expected keyword '{kw}', got '{s}'"),
                span,
            })
        }
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(&self.peek().kind, TokKind::Ident(s) if s == kw)
    }

    fn expect_tok(&mut self, expected: TokKind, label: &str) -> Result<Span, ParseError> {
        let t = self.bump();
        if t.kind == expected {
            Ok(t.span)
        } else {
            Err(ParseError {
                message: format!("expected {label}, got {:?}", t.kind),
                span: t.span,
            })
        }
    }

    /// Parses a strictly non-wildcard dotted identifier path (`a.b.c`).
    fn parse_dotted_path(&mut self) -> Result<(String, Span), ParseError> {
        let (mut path, span) = self.expect_ident("identifier path")?;
        while self.peek().kind == TokKind::Dot {
            self.bump();
            let (seg, _) = self.expect_ident("path segment")?;
            path.push('.');
            path.push_str(&seg);
        }
        Ok((path, span))
    }

    /// Parses a wildcard bind target strictly of the form `<ident>[.<ident>]*.*`.
    fn parse_wildcard_prefix(&mut self) -> Result<(String, Span), ParseError> {
        let (mut prefix, span) = self.expect_ident("view prefix")?;
        let mut saw_star = false;
        while self.peek().kind == TokKind::Dot {
            self.bump();
            if self.peek().kind == TokKind::Star {
                self.bump();
                saw_star = true;
                break;
            }
            let (seg, _) = self.expect_ident("path segment")?;
            prefix.push('.');
            prefix.push_str(&seg);
        }
        if !saw_star {
            return Err(ParseError {
                message: format!(
                    "wildcard `bind` expects `<view>.*` (e.g., `bind ui.*`), got '{prefix}'"
                ),
                span,
            });
        }
        Ok((prefix, span))
    }

    fn parse_file(&mut self) -> Result<PcmFile, ParseError> {
        let mut imports = Vec::new();
        let mut seen_aliases = BTreeSet::new();
        let mut submounts = Vec::new();
        let mut seen_submounts = BTreeSet::new();
        let mut mounts = Vec::new();
        while self.peek().kind != TokKind::Eof {
            if self.is_kw("import") {
                let imp = self.parse_import()?;
                if !seen_aliases.insert(imp.alias.clone()) {
                    return Err(ParseError {
                        message: format!("duplicate import alias '{}'", imp.alias),
                        span: imp.span,
                    });
                }
                imports.push(imp);
            } else if self.is_kw("submount") {
                let sm = self.parse_submount()?;
                if !seen_submounts.insert(sm.name.clone()) {
                    return Err(ParseError {
                        message: format!("duplicate submount declaration '{}'", sm.name),
                        span: sm.span,
                    });
                }
                submounts.push(sm);
            } else {
                mounts.push(self.parse_mount(true)?);
            }
        }
        for sm in &submounts {
            if seen_aliases.contains(&sm.name) {
                return Err(ParseError {
                    message: format!(
                        "submount '{}' collides with import alias '{}'",
                        sm.name, sm.name
                    ),
                    span: sm.span,
                });
            }
        }
        Ok(PcmFile {
            imports,
            submounts,
            mounts,
        })
    }

    fn parse_import(&mut self) -> Result<ImportDecl, ParseError> {
        let span = self.expect_kw("import")?;
        let path = match self.bump() {
            Tok {
                kind: TokKind::Str(s),
                ..
            } if !s.trim().is_empty() => s,
            other => {
                return Err(ParseError {
                    message: format!(
                        "expected non-empty import path string literal, got {:?}",
                        other.kind
                    ),
                    span: other.span,
                });
            }
        };
        self.expect_kw("as")?;
        let (alias, _) = self.expect_ident("import alias")?;
        Ok(ImportDecl { path, alias, span })
    }

    fn parse_submount(&mut self) -> Result<SubMountDecl, ParseError> {
        let span = self.expect_kw("submount")?;
        let (name, _) = self.expect_ident("submount name")?;
        let component = if self.peek().kind == TokKind::Colon {
            self.bump();
            let (c, _) = self.expect_ident("component name")?;
            c
        } else {
            name.clone()
        };
        let mut machines = Vec::new();
        if self.is_kw("to") {
            self.bump();
            let (first, _) = self.parse_dotted_path()?;
            machines.push(first);
            while self.peek().kind == TokKind::Comma {
                self.bump();
                let (next, _) = self.parse_dotted_path()?;
                machines.push(next);
            }
        }
        self.expect_tok(TokKind::LBrace, "'{'")?;
        let items = self.parse_mount_items()?;
        self.expect_tok(TokKind::RBrace, "'}'")?;
        Ok(SubMountDecl {
            name,
            component,
            machines,
            items,
            span,
        })
    }

    fn parse_mount(&mut self, require_target: bool) -> Result<MountDecl, ParseError> {
        let span = self.expect_kw("mount")?;
        let (component, _) = self.expect_ident("component name")?;
        let mut machines = Vec::new();
        let mut at_slot = None;

        if self.is_kw("at") {
            self.bump();
            let (slot, _) = self.expect_ident("slot name")?;
            at_slot = Some(slot);
        }

        if self.is_kw("to") {
            self.bump();
            let (first, _) = self.parse_dotted_path()?;
            machines.push(first);
            while self.peek().kind == TokKind::Comma {
                self.bump();
                let (next, _) = self.parse_dotted_path()?;
                machines.push(next);
            }
        } else if require_target {
            return Err(ParseError {
                message: format!(
                    "top-level mount '{component}' must specify `to <context>.<machine>`"
                ),
                span: self.peek().span,
            });
        }

        if at_slot.is_none() && self.is_kw("at") {
            self.bump();
            let (slot, _) = self.expect_ident("slot name")?;
            at_slot = Some(slot);
        }

        let (has_body, items) = if self.peek().kind == TokKind::LBrace {
            self.bump();
            let items = self.parse_mount_items()?;
            self.expect_tok(TokKind::RBrace, "'}'")?;
            (true, items)
        } else if require_target {
            return Err(ParseError {
                message: format!("top-level mount '{component}' must have a '{{ ... }}' body"),
                span: self.peek().span,
            });
        } else {
            (false, Vec::new())
        };

        Ok(MountDecl {
            component,
            machines,
            at_slot,
            items,
            has_body,
            span,
        })
    }

    fn parse_mount_items(&mut self) -> Result<Vec<MountItem>, ParseError> {
        let mut items = Vec::new();
        while self.peek().kind != TokKind::RBrace && self.peek().kind != TokKind::Eof {
            if self.is_kw("bind") {
                let span = self.bump().span;
                let (prefix, _) = self.parse_wildcard_prefix()?;
                items.push(MountItem::WildcardBind { prefix, span });
            } else if self.is_kw("on") {
                items.push(self.parse_signal_item()?);
            } else if self.is_kw("mount") {
                let span = self.peek().span;
                let mount = self.parse_mount(false)?;
                items.push(MountItem::SubMount { mount, span });
            } else if self.is_kw("when") {
                let span = self.bump().span;
                let negated = if self.peek().kind == TokKind::Bang {
                    self.bump();
                    true
                } else {
                    false
                };
                let (raw_cond, _) = self.parse_dotted_path()?;
                let cond = if negated {
                    format!("!{raw_cond}")
                } else {
                    raw_cond
                };
                let mount = self.parse_mount(false)?;
                items.push(MountItem::WhenMount { cond, mount, span });
            } else if self.is_kw("match") {
                items.push(self.parse_match_mount()?);
            } else if self.is_kw("each") {
                items.push(self.parse_each_item()?);
            } else if self.is_kw("slot") && self.peek_next_is_extern() {
                items.push(self.parse_extern_slot()?);
            } else if self.is_kw("scroll") {
                items.push(self.parse_scroll_item()?);
            } else {
                // Explicit prop binding: `<prop> <- <path> [| <transform>]*`
                // Policy decisions (such as declassification) are strictly forbidden in `.pcm`!
                let (prop, span) = self.expect_ident("prop name or directive")?;
                self.expect_tok(TokKind::LeftArrow, "'<-'")?;
                let (from, _) = self.parse_dotted_path()?;
                let mut transforms = Vec::new();
                while self.peek().kind == TokKind::Pipe {
                    self.bump();
                    let (tr, _) = self.expect_ident("transform name")?;
                    transforms.push(tr);
                }
                if self.is_kw("declassified") {
                    return Err(ParseError {
                        message: "`declassified` is forbidden in .pcm; declassification policy belongs exclusively in app.rail".into(),
                        span: self.peek().span,
                    });
                }
                items.push(MountItem::PropBind {
                    prop,
                    from,
                    transforms,
                    span,
                });
            }
        }
        Ok(items)
    }

    fn parse_scroll_item(&mut self) -> Result<MountItem, ParseError> {
        let span = self.expect_kw("scroll")?;
        let (slot, _) = self.expect_ident("slot name")?;
        self.expect_tok(TokKind::LBrace, "'{'")?;
        let mut pin = None;
        let mut reveal = None;
        let mut scope = None;
        let mut snap = None;
        let mut smooth = None;
        let mut anchor = None;
        let mut reset = None;
        let mut on_away = None;
        while self.peek().kind != TokKind::RBrace && self.peek().kind != TokKind::Eof {
            if self.is_kw("on") {
                let on_span = self.bump().span;
                let (ev, ev_span) = self.expect_ident("scroll event name ('away')")?;
                if ev != "away" {
                    return Err(ParseError {
                        message: format!("unknown scroll event '{ev}' (expected 'away')"),
                        span: ev_span,
                    });
                }
                self.expect_tok(TokKind::RightArrow, "'->'")?;
                let (fact, _) = self.parse_dotted_path()?;
                if on_away.is_some() {
                    return Err(ParseError {
                        message: "duplicate 'on away' handler in scroll block".into(),
                        span: on_span,
                    });
                }
                on_away = Some(fact);
            } else {
                let (key, kspan) = self.expect_ident("scroll option name")?;
                self.expect_tok(TokKind::Colon, "':'")?;
                match key.as_str() {
                    "pin" => {
                        let tok = self.bump();
                        match tok.kind {
                            TokKind::Str(s) => pin = Some(s),
                            _ => {
                                return Err(ParseError {
                                    message: "expected string literal for scroll `pin` (e.g. \"bottom\")".into(),
                                    span: tok.span,
                                });
                            }
                        }
                    }
                    "reveal" => {
                        let tok = self.bump();
                        match tok.kind {
                            TokKind::Str(s) => reveal = Some(s),
                            _ => {
                                return Err(ParseError {
                                    message: "expected string literal for scroll `reveal` (e.g. \"selected\")".into(),
                                    span: tok.span,
                                });
                            }
                        }
                    }
                    "scope" => {
                        let (path, _) = self.parse_dotted_path()?;
                        scope = Some(path);
                    }
                    "snap" => {
                        let (path, _) = self.parse_dotted_path()?;
                        snap = Some(path);
                    }
                    "smooth" => {
                        let (path, _) = self.parse_dotted_path()?;
                        smooth = Some(path);
                    }
                    "anchor" => {
                        let (path, _) = self.parse_dotted_path()?;
                        anchor = Some(path);
                    }
                    "reset" => {
                        let (path, _) = self.parse_dotted_path()?;
                        reset = Some(path);
                    }
                    _ => {
                        return Err(ParseError {
                            message: format!(
                                "unknown scroll option '{key}' (expected pin, reveal, scope, snap, smooth, anchor, reset, or `on away -> ...`)"
                            ),
                            span: kspan,
                        });
                    }
                }
            }
            if self.peek().kind == TokKind::Comma {
                self.bump();
            }
        }
        self.expect_tok(TokKind::RBrace, "'}'")?;
        Ok(MountItem::ScrollBind {
            slot,
            pin,
            reveal,
            scope,
            snap,
            smooth,
            anchor,
            reset,
            on_away,
            span,
        })
    }

    fn parse_match_mount(&mut self) -> Result<MountItem, ParseError> {
        let span = self.expect_kw("match")?;
        let (discriminant, _) = self.parse_dotted_path()?;
        self.expect_kw("at")?;
        let (slot, _) = self.expect_ident("slot name")?;
        self.expect_tok(TokKind::LBrace, "'{'")?;
        let mut arms = Vec::new();
        let mut seen_variants = BTreeSet::new();
        while self.peek().kind != TokKind::RBrace && self.peek().kind != TokKind::Eof {
            let (variant, vspan) = self.expect_ident("match variant name")?;
            if !seen_variants.insert(variant.clone()) {
                return Err(ParseError {
                    message: format!(
                        "duplicate match variant '{variant}' in `match {discriminant} at {slot}`"
                    ),
                    span: vspan,
                });
            }
            self.expect_tok(TokKind::FatArrow, "'=>'")?;
            let mount = if self.is_kw("mount") {
                self.parse_mount(false)?
            } else {
                let (component, cspan) = self.expect_ident("component name")?;
                let mut machines = Vec::new();
                if self.is_kw("to") {
                    self.bump();
                    let (first, _) = self.parse_dotted_path()?;
                    machines.push(first);
                    while self.peek().kind == TokKind::Comma {
                        self.bump();
                        let (next, _) = self.parse_dotted_path()?;
                        machines.push(next);
                    }
                }
                self.expect_tok(TokKind::LBrace, "'{'")?;
                let items = self.parse_mount_items()?;
                self.expect_tok(TokKind::RBrace, "'}'")?;
                MountDecl {
                    component,
                    machines,
                    at_slot: None,
                    items,
                    has_body: true,
                    span: cspan,
                }
            };
            arms.push(MatchMountArm {
                variant,
                mount,
                span: vspan,
            });
        }
        self.expect_tok(TokKind::RBrace, "'}'")?;
        if arms.is_empty() {
            return Err(ParseError {
                message: format!("empty `match {discriminant} at {slot}` body"),
                span,
            });
        }
        Ok(MountItem::MatchMount {
            discriminant,
            slot,
            arms,
            span,
        })
    }

    fn peek_next_is_extern(&self) -> bool {
        matches!(
            self.toks.get(self.pos + 2).map(|t| &t.kind),
            Some(TokKind::Ident(s)) if s == "extern"
        )
    }

    fn parse_extern_slot(&mut self) -> Result<MountItem, ParseError> {
        let span = self.expect_kw("slot")?;
        let (slot, _) = self.expect_ident("slot name")?;
        self.expect_kw("extern")?;
        let adapter = match self.bump() {
            Tok {
                kind: TokKind::Str(s),
                ..
            } if !s.trim().is_empty() => s,
            other => {
                return Err(ParseError {
                    message: format!(
                        "expected non-empty adapter string literal, got {:?}",
                        other.kind
                    ),
                    span: other.span,
                });
            }
        };
        let mut from = None;
        let mut transforms = Vec::new();
        if self.peek().kind == TokKind::LParen {
            self.bump();
            while self.peek().kind != TokKind::RParen && self.peek().kind != TokKind::Eof {
                if self.is_kw("from") {
                    let opt_span = self.bump().span;
                    if from.is_some() {
                        return Err(ParseError {
                            message: "duplicate `from:` option in extern slot declaration".into(),
                            span: opt_span,
                        });
                    }
                    self.expect_tok(TokKind::Colon, "':'")?;
                    let (path, _) = self.parse_dotted_path()?;
                    from = Some(path);
                    while self.peek().kind == TokKind::Pipe {
                        self.bump();
                        let (tr, _) = self.expect_ident("transform name")?;
                        transforms.push(tr);
                    }
                } else if self.is_kw("declassified") {
                    return Err(ParseError {
                        message: "`declassified` is forbidden in .pcm; declassification policy belongs exclusively in app.rail".into(),
                        span: self.peek().span,
                    });
                } else {
                    return Err(ParseError {
                        message: format!(
                            "unexpected token in extern slot options: {:?}",
                            self.peek().kind
                        ),
                        span: self.peek().span,
                    });
                }
                if self.peek().kind == TokKind::Comma {
                    self.bump();
                }
            }
            self.expect_tok(TokKind::RParen, "')'")?;
        }
        Ok(MountItem::ExternSlot {
            slot,
            adapter,
            from,
            transforms,
            span,
        })
    }

    fn parse_signal_item(&mut self) -> Result<MountItem, ParseError> {
        let span = self.expect_kw("on")?;
        if self.peek().kind == TokKind::Star {
            self.bump();
            self.expect_tok(TokKind::RightArrow, "'->'")?;
            self.expect_tok(TokKind::Star, "'*'")?;
            return Ok(MountItem::WildcardSignal { span });
        }
        let (signal, _) = self.expect_ident("signal name")?;
        self.expect_tok(TokKind::RightArrow, "'->'")?;
        let (send, _) = self.parse_dotted_path()?;
        let mut args = Vec::new();
        if self.peek().kind == TokKind::LParen {
            self.bump();
            while self.peek().kind != TokKind::RParen && self.peek().kind != TokKind::Eof {
                let arg_span = self.peek().span;
                let (name, value) = if matches!(self.peek().kind, TokKind::Ident(_))
                    && self.peek_next().kind == TokKind::Colon
                {
                    let (k, _) = self.expect_ident("arg name")?;
                    self.bump(); // ':'
                    let v = self.parse_signal_arg_value()?;
                    (Some(k), v)
                } else {
                    (None, self.parse_signal_arg_value()?)
                };
                args.push(SignalArg {
                    name,
                    value,
                    span: arg_span,
                });
                if self.peek().kind == TokKind::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect_tok(TokKind::RParen, "')'")?;
        }
        let mut auto_disable = true;
        if self.is_kw("no_disable") {
            self.bump();
            auto_disable = false;
        }
        Ok(MountItem::SignalBind {
            signal,
            send,
            args,
            auto_disable,
            span,
        })
    }

    fn parse_signal_arg_value(&mut self) -> Result<SignalArgValue, ParseError> {
        match self.peek().kind.clone() {
            TokKind::Str(s) => {
                self.bump();
                Ok(SignalArgValue::StringLit(s))
            }
            TokKind::Int(n) => {
                self.bump();
                Ok(SignalArgValue::IntLit(n))
            }
            TokKind::Ident(ref s) if s == "true" => {
                self.bump();
                Ok(SignalArgValue::BoolLit(true))
            }
            TokKind::Ident(ref s) if s == "false" => {
                self.bump();
                Ok(SignalArgValue::BoolLit(false))
            }
            TokKind::Ident(_) => {
                let (p, _) = self.parse_dotted_path()?;
                Ok(SignalArgValue::Path(p))
            }
            other => Err(ParseError {
                message: format!("expected signal argument value, got {other:?}"),
                span: self.peek().span,
            }),
        }
    }

    fn parse_each_item(&mut self) -> Result<MountItem, ParseError> {
        let span = self.expect_kw("each")?;
        let (slot, _) = self.expect_ident("collection slot name")?;
        self.expect_tok(TokKind::LeftArrow, "'<-'")?;
        let (from, _) = self.parse_dotted_path()?;

        let mut key = String::from("id");
        let mut saw_key = false;
        let mut is_virtual = false;
        let mut pin_variants: Vec<String> = Vec::new();
        let mut seen_pins = BTreeSet::new();
        if self.peek().kind == TokKind::LParen {
            self.bump();
            while self.peek().kind != TokKind::RParen && self.peek().kind != TokKind::Eof {
                if self.is_kw("key") {
                    let opt_span = self.bump().span;
                    if saw_key {
                        return Err(ParseError {
                            message: "duplicate `key:` option in `each` declaration".into(),
                            span: opt_span,
                        });
                    }
                    saw_key = true;
                    self.expect_tok(TokKind::Colon, "':'")?;
                    let (k, _) = self.expect_ident("key field")?;
                    key = k;
                } else if self.is_kw("virtual") {
                    let opt_span = self.bump().span;
                    if is_virtual {
                        return Err(ParseError {
                            message: "duplicate `virtual` option in `each` declaration".into(),
                            span: opt_span,
                        });
                    }
                    is_virtual = true;
                } else if self.is_kw("pin") {
                    self.bump();
                    self.expect_tok(TokKind::Colon, "':'")?;
                    let (v, vspan) = self.expect_ident("pinned variant name")?;
                    if !seen_pins.insert(v.clone()) {
                        return Err(ParseError {
                            message: format!("duplicate pinned variant '{v}' in `each {slot}`"),
                            span: vspan,
                        });
                    }
                    pin_variants.push(v);
                    while self.peek().kind == TokKind::Pipe {
                        self.bump();
                        let (next_v, nvspan) = self.expect_ident("pinned variant name")?;
                        if !seen_pins.insert(next_v.clone()) {
                            return Err(ParseError {
                                message: format!(
                                    "duplicate pinned variant '{next_v}' in `each {slot}`"
                                ),
                                span: nvspan,
                            });
                        }
                        pin_variants.push(next_v);
                    }
                } else {
                    return Err(ParseError {
                        message: format!(
                            "unexpected option in `each {slot}`: {:?} (expected `key:`, `virtual`, or `pin:`)",
                            self.peek().kind
                        ),
                        span: self.peek().span,
                    });
                }
                if self.peek().kind == TokKind::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect_tok(TokKind::RParen, "')'")?;
        }

        let body = if self.is_kw("match") {
            let match_span = self.bump().span;
            let (discriminant, _) = self.expect_ident("match discriminant field")?;
            self.expect_tok(TokKind::LBrace, "'{'")?;
            let mut arms = Vec::new();
            let mut seen_variants = BTreeSet::new();
            while self.peek().kind != TokKind::RBrace && self.peek().kind != TokKind::Eof {
                let (variant, arm_span) = self.expect_ident("variant name")?;
                if !seen_variants.insert(variant.clone()) {
                    return Err(ParseError {
                        message: format!("duplicate match variant '{variant}' in `each {slot}`"),
                        span: arm_span,
                    });
                }
                self.expect_tok(TokKind::FatArrow, "'=>'")?;
                let (component, _) = self.expect_ident("variant component")?;
                let (has_body, items) = if self.peek().kind == TokKind::LBrace {
                    self.bump();
                    let items = self.parse_mount_items()?;
                    self.expect_tok(TokKind::RBrace, "'}'")?;
                    (true, items)
                } else {
                    (false, Vec::new())
                };
                arms.push(MatchArm {
                    variant,
                    component,
                    items,
                    has_body,
                    span: arm_span,
                });
            }
            self.expect_tok(TokKind::RBrace, "'}'")?;
            if arms.is_empty() {
                return Err(ParseError {
                    message: format!("empty `match {discriminant}` body in `each {slot}`"),
                    span: match_span,
                });
            }
            EachBody::Match { discriminant, arms }
        } else {
            let component = if self.peek().kind == TokKind::FatArrow || self.is_kw("as") {
                self.bump();
                let (c, _) = self.expect_ident("item component")?;
                Some(c)
            } else {
                None
            };
            let (has_body, items) = if self.peek().kind == TokKind::LBrace {
                self.bump();
                let items = self.parse_mount_items()?;
                self.expect_tok(TokKind::RBrace, "'}'")?;
                (true, items)
            } else if component.is_some() {
                (false, Vec::new())
            } else {
                self.expect_tok(TokKind::LBrace, "'{'")?;
                unreachable!()
            };
            EachBody::Inline {
                component,
                items,
                has_body,
            }
        };

        Ok(MountItem::EachBlock {
            slot,
            from,
            key,
            is_virtual,
            pin_variants,
            body,
            span,
        })
    }
}

/// Parses a `.pcm` source string into a `PcmFile` AST.
pub fn parse_pcm(src: &str) -> Result<PcmFile, ParseError> {
    let toks = tokenize(src)?;
    let mut parser = Parser { toks, pos: 0 };
    parser.parse_file()
}
