//! Comprehensive fuzz & property test battery for `paperclip_html::diff_html` and
//! `PatchedHtmlState` bidirectional DOM/CSSOM parity.

use std::collections::BTreeMap;

use paperclip::{MemoryFileLoader, PcGraph};
use paperclip_html::{diff_html, lower_html_css, HtmlCssOutput, PatchedHtmlState};

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        if max == 0 {
            0
        } else {
            (self.next_u64() as usize) % max
        }
    }
    fn coin(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }
}

fn lower_pc(tokens_pc: &str, main_pc: &str) -> HtmlCssOutput {
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_pc)
        .with_file("main.pc", main_pc);
    let graph = PcGraph::load("main.pc", &loader).expect("load PcGraph");
    lower_html_css(&graph).expect("lower_html_css")
}

fn gen_tokens(rng: &mut Rng) -> String {
    let palette = ["#09090b", "#111827", "#1e1b4b", "#18181b", "#0f172a"];
    let accents = ["#3b82f6", "#818cf8", "#22c55e", "#f43f5e", "#f59e0b", "#06b6d4"];
    let pad = ["4px", "8px", "12px", "16px", "24px"];
    let mut s = String::from("target any\npublic token {\n");
    s.push_str(&format!("  bg: {}\n", palette[rng.range(palette.len())]));
    s.push_str(&format!("  accent: {}\n", accents[rng.range(accents.len())]));
    s.push_str(&format!("  pad: {}\n", pad[rng.range(pad.len())]));
    if rng.coin() {
        s.push_str(&format!("  extra: {}\n", accents[rng.range(accents.len())]));
    }
    s.push_str("}\n");
    s
}

fn gen_doc(rng: &mut Rng) -> String {
    let tags = ["div", "section", "button", "span", "p", "article"];
    let names = ["card", "btn", "ghostBtn", "primaryBtn", "header", "footer", "row", "badge"];
    let colors = ["#3b82f6", "#ef4444", "#22c55e", "t.accent", "t.bg"];
    let texts = [
        "Inspect Tokens",
        "Get Started",
        "Hello World",
        "Blue Button",
        "",
        "Multi word label 123",
    ];

    let num_comps = 1 + rng.range(4);
    let mut out = String::from("target html\nimport \"./tokens.pc\" as t\n\n");

    for c in 0..num_comps {
        if rng.coin() {
            let x = rng.range(600);
            let y = rng.range(400);
            let w = 240 + rng.range(500);
            let h = 140 + rng.range(400);
            out.push_str(&format!("/** @frame(x: {x}, y: {y}, width: {w}, height: {h}) */\n"));
        }
        out.push_str(&format!("public component Comp{c} {{\n"));
        if rng.coin() {
            out.push_str("  variant active\n");
        }
        let root_tag = tags[rng.range(3)];
        let root_name = names[rng.range(names.len())];
        out.push_str(&format!("  render {root_tag} {root_name} {{\n"));
        out.push_str(&format!(
            "    style {{\n      display: flex\n      gap: t.pad\n      background: {}\n      color: {}\n    }}\n",
            colors[rng.range(colors.len())],
            colors[rng.range(colors.len())]
        ));
        let num_kids = rng.range(6);
        for k in 0..num_kids {
            let kind = rng.range(4);
            match kind {
                0 => {
                    // Bare text node
                    let txt = texts[rng.range(texts.len())];
                    out.push_str(&format!("    text \"{txt}\"\n"));
                }
                1 => {
                    // Styled text node (renders as <span>)
                    let txt = texts[rng.range(texts.len())];
                    let col = colors[rng.range(colors.len())];
                    out.push_str(&format!(
                        "    text \"{txt}\" as lbl{k} {{\n      style {{ color: {col} }}\n    }}\n"
                    ));
                }
                2 => {
                    // Element with attributes & nested text
                    let tag = tags[rng.range(tags.len())];
                    let nm = format!("{}_{k}", names[rng.range(names.len())]);
                    let txt = texts[rng.range(texts.len())];
                    let col = colors[rng.range(colors.len())];
                    let attr = if rng.coin() {
                        format!("(title: \"tip-{k}\")")
                    } else {
                        String::new()
                    };
                    out.push_str(&format!(
                        "    {tag} {nm}{attr} {{\n      style {{\n        padding: t.pad\n        color: {col}\n      }}\n      text \"{txt}\"\n    }}\n"
                    ));
                }
                _ => {
                    // Nested container with 0..3 children
                    let inner_n = rng.range(4);
                    out.push_str(&format!("    div group_{k} {{\n      style {{ display: flex }}\n"));
                    for j in 0..inner_n {
                        let txt = texts[rng.range(texts.len())];
                        if rng.coin() {
                            out.push_str(&format!(
                                "      span sub_{j} {{\n        style {{ color: {} }}\n        text \"{txt}\"\n      }}\n",
                                colors[rng.range(colors.len())]
                            ));
                        } else {
                            out.push_str(&format!("      text \"{txt}\"\n"));
                        }
                    }
                    out.push_str("    }\n");
                }
            }
        }
        out.push_str("  }\n}\n\n");
    }
    out
}

#[test]
fn fuzz_300_random_doc_pairs_bidirectional_diff_and_chained_walk_parity() {
    let mut rng = Rng::new(0x5EED_CAFE_B007);

    let mut prev_out = lower_pc(&gen_tokens(&mut rng), &gen_doc(&mut rng));
    let mut chain_state = PatchedHtmlState::from_output(&prev_out);

    for iter in 0..300 {
        let next_tok = gen_tokens(&mut rng);
        let next_doc = gen_doc(&mut rng);
        let next_out = lower_pc(&next_tok, &next_doc);

        // 1. Self-diff must be empty!
        let self_patches = diff_html(&next_out, &next_out);
        assert!(
            self_patches.is_empty(),
            "iter {iter}: diff_html(next, next) must be empty, got {self_patches:?}"
        );

        // 2. Forward diff: prev -> next
        let fwd = diff_html(&prev_out, &next_out);
        let mut s_fwd = PatchedHtmlState::from_output(&prev_out);
        s_fwd
            .apply_patches(&fwd)
            .unwrap_or_else(|e| panic!("iter {iter} fwd apply failed: {e}"));
        let expected_next = PatchedHtmlState::from_output(&next_out);
        assert_eq!(s_fwd, expected_next, "iter {iter}: forward patch parity mismatch");

        // 3. Reverse diff: next -> prev
        let rev = diff_html(&next_out, &prev_out);
        let mut s_rev = expected_next.clone();
        s_rev
            .apply_patches(&rev)
            .unwrap_or_else(|e| panic!("iter {iter} rev apply failed: {e}"));
        assert_eq!(
            s_rev,
            PatchedHtmlState::from_output(&prev_out),
            "iter {iter}: reverse patch parity mismatch"
        );

        // 4. Chained walk across all 300 iterations without ever rehydrating!
        chain_state
            .apply_patches(&fwd)
            .unwrap_or_else(|e| panic!("iter {iter} chain apply failed: {e}"));
        assert_eq!(
            chain_state, expected_next,
            "iter {iter}: chained walk parity mismatch"
        );

        prev_out = next_out;
    }
}

#[test]
fn diff_html_handles_rename_and_mounted_target_empty_to_nonempty_children() {
    use paperclip_html::css::HtmlNode;
    use paperclip_html::HtmlPatch;

    // 1. Renaming an element's `name` must NOT silently leave stale `data-pc-name`!
    let make_out = |node: HtmlNode| {
        let mut out = lower_pc(
            "target any\n",
            "target html\npublic component Stub {\n  render div root {\n    text \"stub\"\n  }\n}\n",
        );
        out.components.clear();
        out.frames = vec![(None, node)];
        out
    };

    let el_a = HtmlNode::Element {
        source_id: "s1".into(),
        virt_id: "v1".into(),
        source_file: Some("canvas.pc".into()),
        instance_path: Vec::new(),
        component_ref: None,
        tag: "div".into(),
        name: Some("ghostBtn".into()),
        class_name: "c1".into(),
        attrs: BTreeMap::new(),
        attr_props: BTreeMap::new(),
        react_instance: None,
        children: vec![HtmlNode::Text {
            source_id: "t1".into(),
            virt_id: "vt1".into(),
            source_file: Some("canvas.pc".into()),
            instance_path: Vec::new(),
            value: "Inspect Tokens".into(),
            prop_name: None,
            class_name: None,
        }],
    };
    let mut el_b = el_a.clone();
    if let HtmlNode::Element { ref mut name, .. } = el_b {
        *name = Some("blueBtn".into());
    }
    let out_a = make_out(el_a);
    let out_b = make_out(el_b);
    let patches = diff_html(&out_a, &out_b);
    assert!(
        !patches.is_empty(),
        "renaming element `name` must emit a patch so data-pc-name stays accurate"
    );

    // 2. MountedTarget transitioning 0 children -> 1 child must emit ReplaceNode so the browser
    //    creates the `data-dw-wrapper="true"` + `data-dw-layer="content"` wrapper cleanly!
    let mount_empty = HtmlNode::MountedTarget {
        source_id: "m1".into(),
        virt_id: "vm1".into(),
        target: "dotwork/skin".into(),
        component_name: "Currents".into(),
        source_file: "currents.pc".into(),
        class_name: "m-cls".into(),
        params: Default::default(),
        bindings: BTreeMap::new(),
        pins: BTreeMap::new(),
        variants: BTreeMap::new(),
        children: Vec::new(),
    };
    let mut mount_wrapped = mount_empty.clone();
    if let HtmlNode::MountedTarget { ref mut children, .. } = mount_wrapped {
        children.push(HtmlNode::Text {
            source_id: "mt1".into(),
            virt_id: "vmt1".into(),
            source_file: None,
            instance_path: Vec::new(),
            value: "Overlay".into(),
            prop_name: None,
            class_name: None,
        });
    }
    let patches_mount = diff_html(&make_out(mount_empty), &make_out(mount_wrapped));
    assert!(
        patches_mount
            .iter()
            .any(|p| matches!(p, HtmlPatch::ReplaceNode { .. })),
        "MountedTarget 0 -> N children must ReplaceNode so wrapper layer is created: {patches_mount:?}"
    );
}
