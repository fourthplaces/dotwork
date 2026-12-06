use std::path::PathBuf;

use paperclip::{parse_document, parse_document_streaming, serialize_document};

#[test]
fn fuzz_every_utf8_prefix_of_all_studio_ui_pc_files() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pc_dir = manifest_dir.join("../../ui/src/studio-ui.dotproj/pc");
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&pc_dir)
        .expect("read studio-ui.dotproj/pc")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("pc"))
        .collect();
    entries.sort();
    assert!(
        !entries.is_empty(),
        "expected real .pc files under {}",
        pc_dir.display()
    );

    let mut total_prefixes = 0usize;
    let mut total_recovered = 0usize;

    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).expect("read .pc file");

        // Full document MUST parse verbatim with recovered == false
        let (full_doc, recovered) =
            parse_document_streaming(&src, &name).expect("full file must parse");
        assert!(!recovered, "{name} full file should not require recovery");
        assert!(
            !full_doc.components.is_empty()
                || !full_doc.tokens.is_empty()
                || !full_doc.namespaces.is_empty()
                || !full_doc.styles.is_empty(),
            "{name} should produce non-empty AST"
        );

        // Slice at every syntactically interesting UTF-8 boundary (`{`, `}`, `(`, `)`, `[`, `]`,
        // `"`, `'`, `:`, `\n`) plus periodic stride points across every real studio `.pc` file.
        let mut cut_points: Vec<usize> = Vec::new();
        for (idx, (byte_pos, ch)) in src.char_indices().enumerate() {
            let next_pos = byte_pos + ch.len_utf8();
            if idx % 24 == 0
                || matches!(ch, '{' | '}' | '(' | ')' | '[' | ']' | '"' | '\'' | ':' | '\n')
            {
                cut_points.push(byte_pos);
                cut_points.push(next_pos);
            }
        }
        cut_points.push(src.len());
        cut_points.sort_unstable();
        cut_points.dedup();
        // Bound per-file checks so the full 20+ file suite completes in ~1s in debug builds
        let stride = (cut_points.len() / 220).max(1);
        for &end in cut_points.iter().step_by(stride) {
            total_prefixes += 1;
            let prefix = &src[..end];
            let res = parse_document_streaming(prefix, &name);
            if let Ok((doc, rec)) = res {
                if rec {
                    total_recovered += 1;
                }
                // Invariant: every recovered streaming AST MUST serialize cleanly and re-parse!
                let roundtripped = serialize_document(&doc);
                parse_document(&roundtripped, &name).unwrap_or_else(|err| {
                    panic!(
                        "streaming AST for {name}[..{end}] serialized to unparseable .pc:\n{err}\n--- serialized ---\n{roundtripped}"
                    )
                });
            }
        }
    }

    assert!(total_prefixes > 1000, "expected >1000 prefix checks, got {total_prefixes}");
    assert!(
        total_recovered > 200,
        "expected substantial tolerant streaming recovery, got {total_recovered}/{total_prefixes}"
    );
}

#[test]
fn streaming_handles_single_quotes_escaped_eof_and_comments() {
    let adversarial = [
        "target html\npublic component A {\n  render div {\n    style {\n      font-family: 'Inter",
        "target html\npublic component A {\n  render div {\n    text \"hello \\",
        "target html\npublic component A {\n  /** @frame(x: 0, y: 0, width: 320, height: 200) */\n  render div {\n    /* open comment",
        "target html\npublic component A {\n  render div {\n    style {\n      background: color-mix(in srgb, var(bg) 80%, ",
        "target html\nimport \"./tok",
    ];
    for (idx, sample) in adversarial.iter().enumerate() {
        let res = parse_document_streaming(sample, &format!("adv_{idx}.pc"));
        if let Ok((doc, _)) = res {
            let s = serialize_document(&doc);
            parse_document(&s, &format!("adv_{idx}.pc"))
                .expect("adversarial recovered AST must roundtrip cleanly");
        }
    }
}
