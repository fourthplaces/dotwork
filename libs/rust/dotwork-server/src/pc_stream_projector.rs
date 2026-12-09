//! Incremental JSON-to-Paperclip stream projector for live token-to-canvas patching.
//!
//! As the LLM streams JSON tokens for `project_write_pc`, `dotwork_pc_stream`, or `patch_pc_text`,
//! this projector incrementally extracts:
//! - live `thought` text (for immediate Studio activity feedback in `< 1s`),
//! - target `.pc` `path`, and
//! - either full-file `.pc` prefixes (`content`/`chunk`) OR mid-file spliced patches
//!   (`oldText` -> partial `newText`, including multi-hunk `patches: [...]`), balancing open braces,
//!   parens, quotes, and comments *before* the trailing sibling artboards so every untouched
//!   artboard stays rock-solid while the edited/new component materializes live at 20fps!

/// Extracted incremental string value from a partially-streamed JSON payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialJsonString {
    pub value: String,
    pub complete: bool,
    /// Byte index in the source JSON right after the closing `"` (or `src.len()` if incomplete).
    pub end_offset: usize,
}

/// Live projection emitted from the currently-streaming LLM JSON buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedPcStream {
    pub action: String,
    pub path: Option<String>,
    pub pc_source: String,
}

/// Scan `raw` (skipping JSON string contents accurately) starting at `from` for the next JSON
/// object property `"<key>" : "<value>"` and incrementally unescape its string value.
pub fn extract_partial_json_string_from(
    raw: &str,
    from: usize,
    key: &str,
) -> Option<PartialJsonString> {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = from.min(len);

    while i < len {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        // Parse this JSON string token.
        let (decoded, closed, next_i) = decode_json_string(raw, i);
        if !closed {
            return None;
        }
        let mut j = skip_ws(bytes, next_i);
        if j < len && bytes[j] == b':' {
            j = skip_ws(bytes, j + 1);
            if decoded == key && j < len && bytes[j] == b'"' {
                let (val, complete, end_offset) = decode_json_string(raw, j);
                return Some(PartialJsonString {
                    value: val,
                    complete,
                    end_offset,
                });
            }
            // Advance past `:` so nested object keys inside the value can still be scanned.
            i = j;
            continue;
        }
        i = next_i;
    }
    None
}

/// Convenience wrapper scanning from byte 0.
pub fn extract_partial_json_string(raw: &str, key: &str) -> Option<PartialJsonString> {
    extract_partial_json_string_from(raw, 0, key)
}

/// Extract all `(oldText, newText)` pairs (completed or currently streaming) from a partial
/// `patch_pc_text` JSON payload, supporting both top-level `oldText`/`newText` and
/// `patches: [{ oldText, newText }, ...]`.
pub fn extract_partial_patch_hunks(raw: &str) -> Vec<(String, PartialJsonString)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let Some(old_part) = extract_partial_json_string_from(raw, cursor, "oldText") else {
            break;
        };
        if !old_part.complete {
            break;
        }
        cursor = old_part.end_offset;
        let Some(new_part) = extract_partial_json_string_from(raw, cursor, "newText") else {
            break;
        };
        let end = new_part.end_offset;
        let complete = new_part.complete;
        out.push((old_part.value, new_part));
        if !complete {
            break;
        }
        cursor = end;
    }
    out
}

/// Project a partial LLM JSON buffer into a live `.pc` source preview ready for
/// `SessionStore::stream_pc_chunk`.
///
/// `resolve_base_file` is invoked lazily only when projecting `patch_pc_text` so full-file writes
/// never touch the workspace store.
pub fn project_streaming_pc<F>(
    raw_json: &str,
    default_path: Option<&str>,
    resolve_base_file: F,
) -> Option<ProjectedPcStream>
where
    F: FnOnce(&str) -> Option<String>,
{
    let action_part = extract_partial_json_string(raw_json, "action")?;
    if !action_part.complete {
        return None;
    }
    let action = action_part.value;
    let path_opt = extract_partial_json_string(raw_json, "path")
        .filter(|p| p.complete && !p.value.trim().is_empty())
        .map(|p| p.value)
        .or_else(|| default_path.map(str::to_string));

    match action.as_str() {
        "project_write_pc" => {
            let content = extract_partial_json_string(raw_json, "content")?;
            if content.value.trim().len() < 16 {
                return None;
            }
            Some(ProjectedPcStream {
                action,
                path: path_opt,
                pc_source: content.value,
            })
        }
        "dotwork_pc_stream" | "pc_stream" => {
            // Only preview "replace" or "commit" streams with substantial content.
            if let Some(mode) = extract_partial_json_string(raw_json, "mode") {
                if mode.complete && mode.value == "abort" {
                    return None;
                }
            }
            let chunk = extract_partial_json_string(raw_json, "chunk")?;
            if chunk.value.trim().len() < 16 {
                return None;
            }
            Some(ProjectedPcStream {
                action,
                path: path_opt,
                pc_source: chunk.value,
            })
        }
        "patch_pc_text" => {
            let target_path = path_opt.as_deref()?;
            let hunks = extract_partial_patch_hunks(raw_json);
            if hunks.is_empty() {
                return None;
            }
            let base = resolve_base_file(target_path)?;
            let mut working = base;
            let mut applied_any = false;
            for (old_text, new_part) in hunks {
                if old_text.is_empty() {
                    continue;
                }
                if new_part.complete {
                    if working.matches(&old_text).count() == 1 {
                        working = working.replacen(&old_text, &new_part.value, 1);
                        applied_any = true;
                    }
                } else if let Some(spliced) =
                    splice_midfile_partial_patch(&working, &old_text, &new_part.value)
                {
                    working = spliced;
                    applied_any = true;
                }
            }
            if !applied_any {
                return None;
            }
            Some(ProjectedPcStream {
                action,
                path: Some(target_path.to_string()),
                pc_source: working,
            })
        }
        _ => None,
    }
}

/// Splice a half-streamed `partial_new` in place of a unique `old_text` inside a multi-component
/// `.pc` file while keeping every trailing sibling component syntactically intact!
///
/// Strategy (inspired by `paperclip-lsp`'s mid-file tolerant parser):
/// 1. Only splice completed lines of `partial_new` (drop the trailing half-typed line after the
///    last `\n`, unless `old_text` itself is single-line and `partial_new` ends with a delimiter).
/// 2. Compute the net delimiter balance (`{ }`, `( )`, `[ ]`, quotes, block comments) of `old_text`
///    vs. the completed prefix of `partial_new`.
/// 3. Auto-close any open quote/comment and any extra `{` / `(` / `[` opened by `partial_new`
///    *before* concatenating `suffix`. If `partial_new` has closed *more* delimiters than
///    `old_text` opened (transient imbalance), return `None` so the canvas keeps last-known-good.
pub fn splice_midfile_partial_patch(
    base_file: &str,
    old_text: &str,
    partial_new: &str,
) -> Option<String> {
    if old_text.is_empty() || base_file.matches(old_text).count() != 1 {
        return None;
    }
    let start = base_file.find(old_text)?;
    let prefix = &base_file[..start];
    let suffix = &base_file[start + old_text.len()..];

    // Prefer completed lines so half-typed CSS property names or keywords never bleed into `suffix`.
    let safe_slice = if let Some(last_nl) = partial_new.rfind('\n') {
        &partial_new[..=last_nl]
    } else if !old_text.contains('\n') && partial_new.len() >= 4 {
        partial_new
    } else {
        return None;
    };

    if safe_slice.trim().is_empty() {
        return None;
    }

    let old_bal = scan_pc_balance(old_text);
    let new_bal = scan_pc_balance(safe_slice);

    // If the partial slice closed more outer blocks than `old_text` balanced, wait for more tokens.
    if new_bal.curly < old_bal.curly
        || new_bal.paren < old_bal.paren
        || new_bal.bracket < old_bal.bracket
    {
        return None;
    }

    let mut repaired = String::with_capacity(safe_slice.len() + 16);
    repaired.push_str(safe_slice);

    if new_bal.in_block_comment {
        repaired.push_str(" */");
    }
    if let Some(q) = new_bal.in_quote {
        repaired.push(q);
    }
    // Close extra open delimiters in LIFO order approximated by `)` / `]` before `}`.
    for _ in 0..(new_bal.paren - old_bal.paren) {
        repaired.push(')');
    }
    for _ in 0..(new_bal.bracket - old_bal.bracket) {
        repaired.push(']');
    }
    let extra_curly = (new_bal.curly - old_bal.curly) as usize;
    if extra_curly > 0 {
        if !repaired.ends_with('\n') {
            repaired.push('\n');
        }
        for _ in 0..extra_curly {
            repaired.push_str("}\n");
        }
    }

    let mut out = String::with_capacity(prefix.len() + repaired.len() + suffix.len());
    out.push_str(prefix);
    out.push_str(&repaired);
    out.push_str(suffix);
    Some(out)
}

#[derive(Debug, Default)]
struct DelimBalance {
    curly: i32,
    paren: i32,
    bracket: i32,
    in_quote: Option<char>,
    in_block_comment: bool,
}

fn scan_pc_balance(src: &str) -> DelimBalance {
    let mut bal = DelimBalance::default();
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_line_comment = false;

    while i < len {
        let b = bytes[i];
        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if bal.in_block_comment {
            if b == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                bal.in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if let Some(q) = bal.in_quote {
            if b == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if b == q as u8 {
                bal.in_quote = None;
            }
            i += 1;
            continue;
        }

        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            bal.in_block_comment = true;
            i += 2;
            continue;
        }
        match b {
            b'"' => bal.in_quote = Some('"'),
            b'\'' => bal.in_quote = Some('\''),
            b'{' => bal.curly += 1,
            b'}' => bal.curly -= 1,
            b'(' => bal.paren += 1,
            b')' => bal.paren -= 1,
            b'[' => bal.bracket += 1,
            b']' => bal.bracket -= 1,
            _ => {}
        }
        i += 1;
    }
    bal
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Decode a JSON string starting at the opening `"` byte `start_quote`.
/// Returns `(decoded, closed, next_byte_index)`.
fn decode_json_string(raw: &str, start_quote: usize) -> (String, bool, usize) {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = start_quote + 1;
    let mut out = String::new();

    while i < len {
        let b = bytes[i];
        if b == b'"' {
            return (out, true, i + 1);
        }
        if b == b'\\' {
            if i + 1 >= len {
                // Truncated mid-escape at end of current token chunk.
                return (out, false, len);
            }
            let esc = bytes[i + 1];
            match esc {
                b'"' => {
                    out.push('"');
                    i += 2;
                }
                b'\\' => {
                    out.push('\\');
                    i += 2;
                }
                b'/' => {
                    out.push('/');
                    i += 2;
                }
                b'n' => {
                    out.push('\n');
                    i += 2;
                }
                b'r' => {
                    out.push('\r');
                    i += 2;
                }
                b't' => {
                    out.push('\t');
                    i += 2;
                }
                b'b' => {
                    out.push('\u{0008}');
                    i += 2;
                }
                b'f' => {
                    out.push('\u{000C}');
                    i += 2;
                }
                b'u' => {
                    if i + 6 > len {
                        // Truncated mid-`\uXXXX`.
                        return (out, false, len);
                    }
                    let hex = &raw[i + 2..i + 6];
                    if let Ok(code) = u16::from_str_radix(hex, 16) {
                        if let Some(ch) = char::from_u32(u32::from(code)) {
                            out.push(ch);
                        }
                    }
                    i += 6;
                }
                other => {
                    out.push(other as char);
                    i += 2;
                }
            }
            continue;
        }
        // Copy UTF-8 char cleanly.
        if let Some(ch) = raw[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (out, false, len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_partial_json_strings_across_escapes_and_ignores_nested_mentions() {
        let partial = r##"{"thought":"Updating \"content\" inside LiquidMorphBlob","action":"project_write_pc","args":{"path":"crazy-motion.pc","content":"target html\npublic component Demo {\n  render div {\n    style {\n      background: \"#00ff88\"\n    }"##;
        let thought = extract_partial_json_string(partial, "thought").unwrap();
        assert!(thought.complete);
        assert!(thought.value.contains("\"content\""));

        // Must NOT match the `"content"` mentioned inside `thought`!
        let content = extract_partial_json_string(partial, "content").unwrap();
        assert!(!content.complete);
        assert!(content.value.starts_with("target html\npublic component Demo"));
        assert!(content.value.contains("background: \"#00ff88\""));
    }

    #[test]
    fn midfile_splice_preserves_sibling_artboards_and_parses_cleanly() {
        let base = r#"target html

public component First {
  render div blob {
    style {
      width: 120px
      background: #ff00aa
    }
  }
}

public component Sibling {
  render div box {
    style {
      width: 80px
      background: #00aaff
    }
  }
}
"#;
        let old = "  render div blob {\n    style {\n      width: 120px\n      background: #ff00aa\n    }\n  }";
        // Half-streamed replacement: opened a new variant + style block and stopped mid-line!
        let partial_new = "  variant wiggle\n  render div blob {\n    style {\n      width: 140px\n      background: #00ff88\n      border-ra";

        let spliced = splice_midfile_partial_patch(base, old, partial_new)
            .expect("should splice completed lines safely");
        assert!(spliced.contains("public component Sibling"));
        assert!(spliced.contains("background: #00ff88"));
        assert!(!spliced.contains("border-ra"));

        let (doc, _rec) = paperclip::parse_document_streaming(&spliced, "test.pc")
            .expect("spliced mid-file stream must parse cleanly");
        assert_eq!(doc.components.len(), 2);
        assert_eq!(doc.components[0].name, "First");
        assert_eq!(doc.components[1].name, "Sibling");
    }

    #[test]
    fn projects_multi_hunk_patch_pc_text_live() {
        let base = "target html\n\npublic component A {\n  render div a {\n    style {\n      color: #111\n    }\n  }\n}\n\npublic component B {\n  render div b {\n    style {\n      color: #222\n    }\n  }\n}\n";
        let partial_json = r#"{"thought":"Recoloring A and B","action":"patch_pc_text","args":{"path":"a.pc","patches":[{"oldText":"      color: #111","newText":"      color: #0f0"},{"oldText":"    style {\n      color: #222\n    }","newText":"    style {\n      color: #0ff\n      opacity: 0."#;
        let proj = project_streaming_pc(partial_json, Some("a.pc"), |_| Some(base.to_string()))
            .expect("should project multi-hunk stream");
        assert!(proj.pc_source.contains("color: #0f0"));
        assert!(proj.pc_source.contains("color: #0ff"));
        let (doc, _) = paperclip::parse_document_streaming(&proj.pc_source, "a.pc")
            .expect("multi-hunk projected doc must parse");
        assert_eq!(doc.components.len(), 2);
    }
}
