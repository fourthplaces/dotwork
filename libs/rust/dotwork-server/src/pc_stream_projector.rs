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
    splice_midfile_partial_patch_at(base_file, start, start + old_text.len(), partial_new)
}

/// Byte-range variant of [`splice_midfile_partial_patch`] used by Fast Lane `@edit lines` and
/// `@edit component` (immune to duplicate-substring ambiguity!).
pub fn splice_midfile_partial_patch_at(
    base_file: &str,
    start: usize,
    end: usize,
    partial_new: &str,
) -> Option<String> {
    if start > end || end > base_file.len() {
        return None;
    }
    let prefix = &base_file[..start];
    let old_text = &base_file[start..end];
    let suffix = &base_file[end..];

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

// =============================================================================
// Fast Lane Raw `.pc` Streaming Protocol (`@edit` / `@append` + ```pc ... ```)
// =============================================================================

/// Target addressed by a Fast Lane raw-code streaming header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FastLaneTarget {
    /// Replace an entire component block by name (`@edit <path> component <Name>`).
    Component(String),
    /// Replace a 1-indexed inclusive line range (`@edit <path> lines <start>-<end>`).
    Lines { start: usize, end: usize },
    /// Append new `.pc` content to the end of the file (`@append <path>`).
    Append,
    /// Replace the entire file (`@edit <path> full`).
    Full,
}

/// Incremental parse result of a raw Fast Lane LLM response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastLaneParse {
    pub path: String,
    pub target: FastLaneTarget,
    /// Raw `.pc` code accumulated inside the fenced block so far (empty until opening fence).
    pub code: String,
    /// True once the closing ``` fence has arrived.
    pub code_complete: bool,
    /// Plain-text user reply streaming *after* the closing ``` fence.
    pub reply: String,
}

/// Format a `.pc` source slice with 1-indexed line numbers (`142 |   render div {`) so the LLM
/// can emit zero-echo `@edit <file> lines <start>-<end>` ranges accurately.
pub fn format_numbered_pc_lines(source: &str, start_line_1based: usize) -> String {
    let mut out = String::with_capacity(source.len() + source.lines().count() * 8);
    for (idx, line) in source.lines().enumerate() {
        let ln = start_line_1based + idx;
        out.push_str(&format!("{ln} | {line}\n"));
    }
    out
}

/// Return byte range `(start_byte, end_byte)` in `base_file` for a 1-indexed inclusive line range
/// `(start_line..=end_line)`, including the trailing newline of `end_line` if present.
pub fn line_range_byte_span(
    base_file: &str,
    start_line: usize,
    end_line: usize,
) -> Result<(usize, usize), String> {
    if start_line == 0 || end_line < start_line {
        return Err(format!(
            "Invalid 1-indexed line range {start_line}-{end_line}."
        ));
    }
    let mut line_starts: Vec<usize> = vec![0];
    for (idx, b) in base_file.bytes().enumerate() {
        if b == b'\n' && idx + 1 < base_file.len() {
            line_starts.push(idx + 1);
        }
    }
    let total_lines = line_starts.len();
    if start_line > total_lines {
        return Err(format!(
            "startLine {start_line} exceeds file length ({total_lines} lines)."
        ));
    }
    let clamped_end = end_line.min(total_lines);
    let start_byte = line_starts[start_line - 1];
    let end_byte = if clamped_end < total_lines {
        line_starts[clamped_end]
    } else {
        base_file.len()
    };
    Ok((start_byte, end_byte))
}

/// Strip accidental `142 | ` line-number prefixes if the model copied them from a numbered slice.
pub fn strip_accidental_line_numbers(code: &str) -> String {
    let non_empty: Vec<&str> = code.lines().filter(|l| !l.trim().is_empty()).collect();
    if non_empty.is_empty() {
        return code.to_string();
    }
    let numbered_count = non_empty.iter().filter(|l| split_line_prefix(l).is_some()).count();
    if numbered_count * 2 < non_empty.len() {
        return code.to_string();
    }
    let had_trailing_nl = code.ends_with('\n');
    let mut out = String::with_capacity(code.len());
    for (idx, line) in code.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if let Some(rest) = split_line_prefix(line) {
            out.push_str(rest);
        } else {
            out.push_str(line);
        }
    }
    if had_trailing_nl {
        out.push('\n');
    }
    out
}

fn split_line_prefix(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let digit_end = trimmed.find(|c: char| !c.is_ascii_digit())?;
    if digit_end == 0 {
        return None;
    }
    let after_digits = &trimmed[digit_end..];
    let after_pipe = after_digits.strip_prefix(" | ").or_else(|| after_digits.strip_prefix(" |"))?;
    Some(after_pipe)
}

/// Detect and incrementally parse a Fast Lane raw `.pc` response (`@edit ...` or `@append ...`).
/// Returns `None` if the buffer does not start with a Fast Lane directive (e.g. JSON tool call).
pub fn parse_fast_lane(raw: &str, default_path: Option<&str>) -> Option<FastLaneParse> {
    let trimmed_start = raw.trim_start_matches(|c: char| c.is_ascii_whitespace());
    if !trimmed_start.starts_with("@edit") && !trimmed_start.starts_with("@append") {
        return None;
    }
    let first_nl = trimmed_start.find('\n')?;
    let header_line = trimmed_start[..first_nl].trim();
    let (path, target) = parse_fast_lane_header(header_line, default_path)?;

    let rest = &trimmed_start[first_nl + 1..];
    // Find opening ``` fence line.
    let mut offset = 0usize;
    let mut code_start: Option<usize> = None;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if line.ends_with('\n') {
                code_start = Some(offset + line.len());
            }
            break;
        }
        if !trimmed.is_empty() {
            // Unexpected non-fence text right after directive; wait or reject cleanly.
            return None;
        }
        offset += line.len();
    }

    let Some(c_start) = code_start else {
        return Some(FastLaneParse {
            path,
            target,
            code: String::new(),
            code_complete: false,
            reply: String::new(),
        });
    };

    let after_open = &rest[c_start..];
    // Scan line-by-line for the closing ``` fence.
    let mut scan = 0usize;
    for line in after_open.split_inclusive('\n') {
        if line.trim() == "```" {
            let raw_code = &after_open[..scan];
            let code = strip_accidental_line_numbers(raw_code);
            let reply_start = scan + line.len();
            let reply = after_open[reply_start..].trim().to_string();
            return Some(FastLaneParse {
                path,
                target,
                code,
                code_complete: true,
                reply,
            });
        }
        scan += line.len();
    }

    // Still streaming inside the ```pc block.
    // Drop a trailing partial `` ` `` / `` `` `` line that might be the closing fence starting.
    let raw_code = if let Some(last_nl) = after_open.rfind('\n') {
        let tail = after_open[last_nl + 1..].trim();
        if tail == "`" || tail == "``" || tail == "```" {
            &after_open[..=last_nl]
        } else {
            after_open
        }
    } else {
        after_open
    };

    Some(FastLaneParse {
        path,
        target,
        code: strip_accidental_line_numbers(raw_code),
        code_complete: false,
        reply: String::new(),
    })
}

fn parse_fast_lane_header(
    header: &str,
    default_path: Option<&str>,
) -> Option<(String, FastLaneTarget)> {
    let tokens: Vec<&str> = header.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    match tokens[0] {
        "@append" => {
            let path = tokens
                .get(1)
                .copied()
                .or(default_path)
                .map(|p| p.trim_matches('"').trim_matches('\'').to_string())?;
            if path.is_empty() {
                return None;
            }
            Some((path, FastLaneTarget::Append))
        }
        "@edit" => {
            let path = tokens
                .get(1)?
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            let mode = tokens.get(2).copied().unwrap_or("full");
            match mode {
                "component" => {
                    let comp = tokens.get(3)?.trim_matches('"').trim_matches('\'').to_string();
                    if comp.is_empty() {
                        return None;
                    }
                    Some((path, FastLaneTarget::Component(comp)))
                }
                "lines" | "line" => {
                    let spec = tokens.get(3)?;
                    let (a, b) = if let Some((l, r)) = spec.split_once('-').or_else(|| spec.split_once(':')) {
                        (l.trim_start_matches('L').parse::<usize>().ok()?, r.trim_start_matches('L').parse::<usize>().ok()?)
                    } else {
                        let single = spec.trim_start_matches('L').parse::<usize>().ok()?;
                        (single, single)
                    };
                    Some((path, FastLaneTarget::Lines { start: a, end: b }))
                }
                "full" => Some((path, FastLaneTarget::Full)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Apply a Fast Lane parse (either streaming mid-fence or final) onto `base_file`, returning the
/// full `.pc` document ready for live preview streaming or off-screen commit validation.
///
/// For `FastLaneTarget::Component`, pass `component_line_range` (`(line_start, line_end)`, 1-based
/// inclusive from `ComponentSlice`) so splicing uses exact line byte offsets — immune to CRLF or
/// duplicate-substring quirks — and automatically preserves any leading `/** @frame(...) */` doc
/// comment if the model omitted it when rewriting the component.
pub fn apply_fast_lane_to_source(
    parsed: &FastLaneParse,
    base_file: Option<&str>,
    component_line_range: Option<(usize, usize)>,
) -> Result<Option<String>, String> {
    let code = parsed.code.as_str();
    if code.trim().is_empty() {
        return Ok(None);
    }

    match &parsed.target {
        FastLaneTarget::Full => Ok(Some(code.to_string())),
        FastLaneTarget::Append => {
            let base = base_file.unwrap_or("");
            if parsed.code_complete {
                let sep = if base.trim().is_empty() { "" } else { "\n\n" };
                Ok(Some(format!("{}{sep}{}\n", base.trim_end(), code.trim())))
            } else {
                // Streaming append at EOF: `parse_document_streaming` recovers open braces cleanly!
                let safe = if let Some(last_nl) = code.rfind('\n') {
                    &code[..=last_nl]
                } else {
                    return Ok(None);
                };
                if safe.trim().is_empty() {
                    return Ok(None);
                }
                let sep = if base.trim().is_empty() { "" } else { "\n\n" };
                Ok(Some(format!("{}{sep}{safe}", base.trim_end())))
            }
        }
        FastLaneTarget::Component(comp_name) => {
            let base = base_file.ok_or_else(|| {
                format!("Base file \"{}\" not found for @edit component {comp_name}.", parsed.path)
            })?;
            let (line_start, line_end) = component_line_range.ok_or_else(|| {
                format!("Component \"{comp_name}\" not found in \"{}\".", parsed.path)
            })?;
            let (mut s_byte, e_byte) = line_range_byte_span(base, line_start, line_end)?;
            // If the existing component span starts with a `/** ... */` doc comment (e.g. `@frame`)
            // and the replacement starts directly with `public component` / `component`, preserve
            // the doc comment verbatim so artboard coordinates never disappear!
            let old_span = &base[s_byte..e_byte];
            if old_span.trim_start().starts_with("/**") && !code.trim_start().starts_with("/**") {
                if let Some(doc_end) = old_span.find("*/") {
                    let after_doc = doc_end + 2;
                    let skip_nl = old_span[after_doc..]
                        .find(|c: char| !c.is_ascii_whitespace())
                        .unwrap_or(0);
                    s_byte += after_doc + skip_nl;
                }
            }
            if parsed.code_complete {
                let mut replacement = code.trim().to_string();
                if e_byte < base.len() && !replacement.ends_with('\n') {
                    replacement.push('\n');
                }
                let mut out = String::with_capacity(base.len() + replacement.len());
                out.push_str(&base[..s_byte]);
                out.push_str(&replacement);
                out.push_str(&base[e_byte..]);
                Ok(Some(out))
            } else {
                Ok(splice_midfile_partial_patch_at(base, s_byte, e_byte, code))
            }
        }
        FastLaneTarget::Lines { start, end } => {
            let base = base_file.ok_or_else(|| {
                format!("Base file \"{}\" not found for @edit lines {start}-{end}.", parsed.path)
            })?;
            let (s_byte, e_byte) = line_range_byte_span(base, *start, *end)?;
            if parsed.code_complete {
                let mut replacement = code.to_string();
                if e_byte < base.len() && !replacement.ends_with('\n') {
                    replacement.push('\n');
                }
                let mut out = String::with_capacity(base.len() + replacement.len());
                out.push_str(&base[..s_byte]);
                out.push_str(&replacement);
                out.push_str(&base[e_byte..]);
                Ok(Some(out))
            } else {
                Ok(splice_midfile_partial_patch_at(base, s_byte, e_byte, code))
            }
        }
    }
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

    #[test]
    fn fast_lane_streams_lines_component_append_and_reply() {
        let base = "target html\n\npublic component A {\n  render div a {\n    style {\n      color: #111\n    }\n  }\n}\n\npublic component B {\n  render div b {\n    style {\n      color: #222\n    }\n  }\n}\n";

        // 1. Mid-stream `@edit a.pc lines 5-7` with half-typed line
        let streaming = "@edit a.pc lines 5-7\n```pc\n    style {\n      color: #00ff88\n      backgr";
        let fl = parse_fast_lane(streaming, None).expect("parse streaming fast lane");
        assert!(!fl.code_complete);
        assert_eq!(fl.target, FastLaneTarget::Lines { start: 5, end: 7 });
        let spliced = apply_fast_lane_to_source(&fl, Some(base), None)
            .unwrap()
            .expect("mid-stream lines splice");
        assert!(spliced.contains("color: #00ff88"));
        assert!(spliced.contains("public component B"));
        assert!(!spliced.contains("backgr"));
        let (doc, _) = paperclip::parse_document_streaming(&spliced, "a.pc").unwrap();
        assert_eq!(doc.components.len(), 2);

        // 2. Completed `@edit a.pc lines 5-7` + streaming reply + accidental line numbers stripped
        let complete = "@edit a.pc lines 5-7\n```pc\n5 |     style {\n6 |       color: #00ff88\n7 |     }\n```\nUpdated A to neon green.";
        let fl2 = parse_fast_lane(complete, None).expect("parse complete fast lane");
        assert!(fl2.code_complete);
        assert_eq!(fl2.reply, "Updated A to neon green.");
        let final_src = apply_fast_lane_to_source(&fl2, Some(base), None)
            .unwrap()
            .expect("final splice");
        assert!(!final_src.contains("5 |"));
        assert!(final_src.contains("color: #00ff88"));
        let doc2 = paperclip::parse_document(&final_src, "a.pc").expect("strict parse");
        assert_eq!(doc2.components.len(), 2);

        // 3. `@append a.pc` streaming new artboard C
        let append_stream = "@append a.pc\n```pc\npublic component C {\n  render div c {\n    style {\n      color: #ff00aa\n";
        let fl3 = parse_fast_lane(append_stream, None).expect("parse append stream");
        let app_src = apply_fast_lane_to_source(&fl3, Some(base), None)
            .unwrap()
            .expect("append preview");
        let (doc3, _) = paperclip::parse_document_streaming(&app_src, "a.pc").unwrap();
        assert_eq!(doc3.components.len(), 3);
        // 4. `@edit a.pc component A` preserves leading `/** @frame(...) */` doc comment even on CRLF!
        let crlf_base = "target html\r\n\r\n/**\r\n * @frame(x: 100, y: 200, width: 320, height: 320)\r\n */\r\npublic component A {\r\n  render div a {\r\n    style {\r\n      color: #111\r\n    }\r\n  }\r\n}\r\n\r\npublic component B {\r\n  render div b {}\r\n}\r\n";
        let comp_edit = "@edit a.pc component A\n```pc\npublic component A {\n  render div a {\n    style {\n      color: #00f5d4\n    }\n  }\n}\n```\nUpdated A.";
        let fl4 = parse_fast_lane(comp_edit, None).expect("parse component edit");
        let comp_out = apply_fast_lane_to_source(&fl4, Some(crlf_base), Some((3, 12)))
            .unwrap()
            .expect("component splice");
        assert!(comp_out.contains("@frame(x: 100, y: 200, width: 320, height: 320)"));
        assert!(comp_out.contains("color: #00f5d4"));
        assert!(comp_out.contains("public component B"));
        let doc4 = paperclip::parse_document(&comp_out, "a.pc").expect("strict parse component edit");
        assert_eq!(doc4.components.len(), 2);
    }
}
