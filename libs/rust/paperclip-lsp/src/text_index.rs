//! UTF-16 line index, span/position conversions, URI <-> path helpers, and identifier scanning.

use std::path::{Component, Path, PathBuf};

use paperclip::Span;

use crate::protocol::{Position, Range};

/// Fast bidirectional mapper between UTF-8 byte offsets and LSP UTF-16 `(line, character)` coordinates.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
    len: usize,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self {
            line_starts,
            len: text.len(),
        }
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.line_starts.get(line).copied().unwrap_or(self.len)
    }

    /// Byte range `[start, end)` of line `line` excluding trailing `\r` / `\n`.
    pub fn line_byte_range(&self, text: &str, line: usize) -> (usize, usize) {
        let start = self.line_start(line);
        let raw_end = self
            .line_starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.len);
        let mut end = raw_end;
        if end > start && text.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end > start && text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        (start, end)
    }

    pub fn line_str<'a>(&self, text: &'a str, line: usize) -> &'a str {
        let (s, e) = self.line_byte_range(text, line);
        &text[s..e]
    }

    pub fn position_at(&self, text: &str, byte_offset: usize) -> Position {
        let clamped = clamp_char_boundary(text, byte_offset.min(text.len()));
        let line = match self.line_starts.binary_search(&clamped) {
            Ok(l) => l,
            Err(next) => next.saturating_sub(1),
        };
        let line_start = self.line_starts[line];
        let utf16_col: u32 = text[line_start..clamped]
            .chars()
            .map(|c| c.len_utf16() as u32)
            .sum();
        Position {
            line: line as u32,
            character: utf16_col,
        }
    }

    pub fn offset_at(&self, text: &str, pos: Position) -> usize {
        let line = pos.line as usize;
        if line >= self.line_starts.len() {
            return text.len();
        }
        let (start, end) = self.line_byte_range(text, line);
        let mut utf16 = 0u32;
        for (rel_byte, ch) in text[start..end].char_indices() {
            if utf16 >= pos.character {
                return start + rel_byte;
            }
            utf16 += ch.len_utf16() as u32;
        }
        end
    }

    pub fn range_for_bytes(&self, text: &str, start: usize, end: usize) -> Range {
        let s = start.min(text.len());
        let e = end.max(s).min(text.len());
        Range::new(self.position_at(text, s), self.position_at(text, e))
    }

    pub fn range_for_span(&self, text: &str, span: Span) -> Range {
        if span.end > span.start && span.end <= text.len() {
            self.range_for_bytes(text, span.start, span.end)
        } else {
            self.range_for_1based_line_col(text, span.line, span.col)
        }
    }

    /// Convert a 1-based `(line, col)` from `paperclip::Diagnostic` or `ParseError` into an LSP `Range`
    /// covering the identifier/token starting at that column (or a 1-char minimum width).
    pub fn range_for_1based_line_col(&self, text: &str, line_1: usize, col_1: usize) -> Range {
        let line0 = line_1.saturating_sub(1).min(self.line_count().saturating_sub(1));
        let col0 = col_1.saturating_sub(1);
        let (line_start, line_end) = self.line_byte_range(text, line0);
        let line_slice = &text[line_start..line_end];

        let mut byte_in_line = line_slice.len();
        for (i, (b_idx, _)) in line_slice.char_indices().enumerate() {
            if i == col0 {
                byte_in_line = b_idx;
                break;
            }
        }
        let start = line_start + byte_in_line;
        let rest = &text[start..line_end];
        let token_len = rest
            .char_indices()
            .take_while(|&(_, c)| is_ident_char(c) || c == '.' || c == '#' || c == '-')
            .last()
            .map(|(idx, c)| idx + c.len_utf8())
            .unwrap_or_else(|| rest.chars().next().map(char::len_utf8).unwrap_or(0));
        let end = (start + token_len).min(line_end);
        self.range_for_bytes(text, start, end)
    }

    pub fn full_document_range(&self, text: &str) -> Range {
        Range::new(Position { line: 0, character: 0 }, self.position_at(text, text.len()))
    }
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

pub fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

pub fn is_valid_pc_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_ident_start(first) && chars.all(is_ident_char)
}

/// Extract the contiguous dotted identifier path (e.g. `midnight.cyan.ink`) containing `offset`,
/// returning `(full_start, full_end, full_text, active_segment_index, segment_start, segment_end)`.
pub fn dotted_path_at(
    text: &str,
    offset: usize,
) -> Option<(usize, usize, String, usize, usize, usize)> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = offset.min(bytes.len());
    if pos == bytes.len() || !(is_ident_char(bytes[pos] as char) || bytes[pos] == b'.') {
        if pos > 0 && is_ident_char(bytes[pos - 1] as char) {
            pos -= 1;
        } else {
            return None;
        }
    }
    if bytes[pos] == b'.' {
        return None;
    }

    let mut start = pos;
    while start > 0 {
        let b = bytes[start - 1];
        if is_ident_char(b as char) || b == b'.' {
            start -= 1;
        } else {
            break;
        }
    }
    let mut end = pos;
    while end < bytes.len() {
        let b = bytes[end];
        if is_ident_char(b as char) || b == b'.' {
            end += 1;
        } else {
            break;
        }
    }

    // Trim leading/trailing dots
    while start < end && bytes[start] == b'.' {
        start += 1;
    }
    while end > start && bytes[end - 1] == b'.' {
        end -= 1;
    }
    if start >= end {
        return None;
    }

    let full = &text[start..end];
    let rel = pos.saturating_sub(start);
    let mut seg_start = start;
    for (seg_idx, part) in full.split('.').enumerate() {
        let seg_end = seg_start + part.len();
        if rel <= seg_end - start {
            return Some((start, end, full.to_string(), seg_idx, seg_start, seg_end));
        }
        seg_start = seg_end + 1;
    }
    None
}

/// Find the byte range of an exact identifier `name` inside `text[search_start..search_end]`
/// respecting identifier word boundaries.
pub fn find_ident_in_slice(
    text: &str,
    search_start: usize,
    search_end: usize,
    name: &str,
) -> Option<(usize, usize)> {
    let mut s = search_start.min(text.len());
    while s > 0 && !text.is_char_boundary(s) {
        s -= 1;
    }
    let mut e = search_end.min(text.len());
    while e > s && !text.is_char_boundary(e) {
        e -= 1;
    }
    if s >= e || name.is_empty() {
        return None;
    }
    let bytes = text.as_bytes();
    let mut cursor = s;
    while cursor < e {
        let Some(rel) = text[cursor..e].find(name) else {
            break;
        };
        let abs = cursor + rel;
        let abs_end = abs + name.len();
        let before_ok = abs == 0 || !is_ident_char(bytes[abs - 1] as char);
        let after_ok = abs_end >= bytes.len() || !is_ident_char(bytes[abs_end] as char);
        if before_ok && after_ok {
            return Some((abs, abs_end));
        }
        let step = text[abs..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        cursor = abs + step;
    }
    None
}

// ---------------------------------------------------------------------------
// Path & URI Normalization
// ---------------------------------------------------------------------------

pub fn normalize_path(path: &str) -> String {
    let p = Path::new(path);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.to_string_lossy().replace('\\', "/")
}

pub fn resolve_relative_path(from_file: &str, import_path: &str) -> String {
    let imp = Path::new(import_path);
    if imp.is_absolute() {
        return normalize_path(import_path);
    }
    let base = Path::new(from_file)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    normalize_path(&base.join(imp).to_string_lossy())
}

pub fn uri_to_path(uri: &str) -> String {
    let raw = if let Some(rest) = uri.strip_prefix("file://localhost") {
        rest
    } else if let Some(rest) = uri.strip_prefix("file://") {
        rest
    } else {
        uri
    };
    let decoded = percent_decode(raw);
    // Strip leading slash on Windows drive paths like `/C:/foo`
    let cleaned = if decoded.len() >= 3
        && decoded.as_bytes()[0] == b'/'
        && decoded.as_bytes()[1].is_ascii_alphabetic()
        && decoded.as_bytes()[2] == b':'
    {
        &decoded[1..]
    } else {
        decoded.as_str()
    };
    normalize_path(cleaned)
}

pub fn path_to_uri(path: &str) -> String {
    let norm = normalize_path(path);
    if norm.starts_with("file://") {
        return norm;
    }
    let mut encoded = String::with_capacity(norm.len() + 8);
    encoded.push_str("file://");
    if !norm.starts_with('/') {
        encoded.push('/');
    }
    for &b in norm.as_bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'/'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b':' => encoded.push(b as char),
            other => {
                encoded.push_str(&format!("%{other:02X}"));
            }
        }
    }
    encoded
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
