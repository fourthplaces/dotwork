use std::path::Path;
use std::time::Instant;

use paperclip::{FsFileLoader, MemoryFileLoader, PcGraph};
use paperclip_html::{
    diff_html, lower_html_css, lower_html_css_with_options, HtmlLowerOptions, HtmlNode,
};

fn assert_no_react_instance(node: &HtmlNode) {
    match node {
        HtmlNode::Element {
            react_instance,
            attr_props,
            children,
            ..
        } => {
            assert!(
                react_instance.is_none(),
                "preview_mode must not allocate react_instance"
            );
            assert!(
                attr_props.is_empty(),
                "preview_mode must not emit attr_props"
            );
            for ch in children {
                assert_no_react_instance(ch);
            }
        }
        HtmlNode::MountedTarget { children, .. } => {
            for ch in children {
                assert_no_react_instance(ch);
            }
        }
        HtmlNode::Text { .. } | HtmlNode::SlotStart { .. } | HtmlNode::SlotEnd { .. } => {}
    }
}

fn generate_nested_slot_pc(depth: usize) -> String {
    let mut s = String::from("target html\n");
    for i in 0..depth {
        s.push_str(&format!(
            "component Wrap{i} {{\n\
               render div frame{i} {{\n\
                 style {{ padding: 8px; display: flex; flexDirection: column }}\n\
                 slot children {{}}\n\
               }}\n\
             }}\n"
        ));
    }
    s.push_str(
        "public component Page {\n\
           render div root {\n\
             style { width: 1440px; height: 900px }\n",
    );
    for i in 0..depth {
        s.push_str(&format!("Wrap{i} {{ "));
    }
    s.push_str("span leaf { text \"hello world\" }");
    for _ in 0..depth {
        s.push_str(" }");
    }
    s.push_str("\n  }\n}\n");
    s
}

#[test]
fn preview_mode_eliminates_exponential_slot_duplication_and_codegen_bloat() {
    let mut prev_preview_bytes = 0usize;
    for depth in [2usize, 4, 6, 8] {
        let src = generate_nested_slot_pc(depth);
        let loader = MemoryFileLoader::default().with_file("page.pc", src);
        let graph = PcGraph::load("page.pc", &loader).expect("load nested slot graph");

        let t0 = Instant::now();
        let full_out = lower_html_css(&graph).expect("full lower");
        let full_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let full_bytes = serde_json::to_vec(&full_out).expect("json full").len();

        let opts = HtmlLowerOptions {
            preview_mode: true,
            ..HtmlLowerOptions::default()
        };
        let t1 = Instant::now();
        let preview_out = lower_html_css_with_options(&graph, &opts).expect("preview lower");
        let preview_ms = t1.elapsed().as_secs_f64() * 1000.0;
        let preview_bytes = serde_json::to_vec(&preview_out).expect("json preview").len();

        assert!(preview_out.css.is_empty(), "preview_mode omits redundant css string");
        for c in &preview_out.components {
            assert!(c.props.is_empty(), "preview_mode omits React prop ASTs");
            assert_no_react_instance(&c.root);
        }
        assert_eq!(preview_out.rules, full_out.rules, "CSS rules stay identical");

        // Verify diff_html on preview outputs produces 0 patches on identical outputs
        let patches = diff_html(&preview_out, &preview_out);
        assert!(patches.is_empty());

        eprintln!(
            "[wave0/nested depth={depth}] full={full_bytes}B ({full_ms:.2}ms) | preview={preview_bytes}B ({preview_ms:.2}ms) | ratio={:.1}x",
            full_bytes as f64 / preview_bytes.max(1) as f64
        );

        if depth == 8 {
            assert!(
                full_bytes > preview_bytes * 10,
                "depth=8 full ({full_bytes}) should demonstrate >10x bloat vs preview ({preview_bytes})"
            );
            assert!(
                preview_bytes < prev_preview_bytes * 2,
                "preview bytes must grow linearly with depth, not exponentially"
            );
        }
        prev_preview_bytes = preview_bytes;
    }

    // Optional local benchmark on any real `.pc` entry via `DOTWORK_BENCH_PC=/path/to/file.pc`.
    if let Ok(bench_path) = std::env::var("DOTWORK_BENCH_PC") {
        let target = Path::new(&bench_path);
        if target.is_file() {
            let loader = FsFileLoader;
            let graph = PcGraph::load(&target.to_string_lossy(), &loader).expect("load bench .pc");

            let t0 = Instant::now();
            let full_out = lower_html_css(&graph).expect("full bench");
            let full_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let full_bytes = serde_json::to_vec(&full_out).expect("full json").len();

            let opts = HtmlLowerOptions {
                preview_mode: true,
                ..HtmlLowerOptions::default()
            };
            let t1 = Instant::now();
            let preview_out = lower_html_css_with_options(&graph, &opts).expect("preview bench");
            let preview_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let preview_bytes = serde_json::to_vec(&preview_out).expect("preview json").len();

            let t2 = Instant::now();
            let patches = diff_html(&preview_out, &preview_out);
            let diff_ms = t2.elapsed().as_secs_f64() * 1000.0;
            assert!(patches.is_empty());

            eprintln!(
                "[wave0/{bench_path}] full={full_bytes}B ({full_ms:.2}ms) | preview={preview_bytes}B ({preview_ms:.2}ms) | ratio={:.1}x | diff_noop={diff_ms:.2}ms",
                full_bytes as f64 / preview_bytes.max(1) as f64
            );
        }
    }
}
