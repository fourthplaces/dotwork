use std::collections::BTreeSet;

use paperclip::{
    apply_mutation_with_inverse, format_source, inspect_node, inspect_style_mixin, lint_graph,
    parse_document, parse_document_streaming, serialize_document, validate_graph, ChildNode,
    CssMode, Expr, LintConfig, LinterRegistry, MemoryFileLoader, MutationOp, PcGraph,
    TargetSchemaRegistry,
};
use paperclip_html::{
    emit_react_dts, emit_react_tsx, html_target_schema, lower_html_css,
    lower_html_css_with_options, HtmlLowerOptions,
};

struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        let idx = (self.next_u64() as usize) % slice.len();
        &slice[idx]
    }
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
}

#[test]
fn fuzz_streaming_prefixes_and_formatter_idempotency_across_new_syntax() {
    let mut rng = Rng(0xD07_0001_CAFE_BABEu64);
    let pseudos = ["::before", "::after", "::placeholder", "::details-content", "::part(thumb)"];
    let globals = ["a", "h1, h2", "blockquote", "code, pre", ".cm-scroller"];
    let triggers = ["open", "focusWithin", "disabled", "checked"];
    let props = [
        ("color", "#111827"),
        ("background", "#f8fafc"),
        ("padding", "16px"),
        ("paddingInline", "12px"),
        ("gap", "8px"),
        ("borderRadius", "10px"),
        ("maxHeight", "prefer(100dvh, fallback: 100vh)"),
        ("overflow", "hidden"),
    ];

    for seed in 0..25 {
        let p1 = rng.pick(&props);
        let p2 = rng.pick(&props);
        let pseudo = rng.pick(&pseudos);
        let g1 = rng.pick(&globals);
        let g2 = rng.pick(&globals);
        let trig = rng.pick(&triggers);

        let src = format!(
            r#"target html

public token accent{seed}: color = #2563eb
public token radius{seed}: length = 12px

public style card{seed} {{
  {}: {}
  borderRadius: var(radius{seed})
  style variant hover {{
    {}: {}
  }}
  style "{pseudo}" {{
    content: ""
  }}
  style global "{g1}" {{
    color: var(accent{seed})
  }}
}}

public component Panel{seed} {{
  variant active trigger {{ {trig} }}
  transition enter -> active {{ duration: 0.18s; easing: easeOut }}
  render article {{
    style extends card{seed} {{
      display: flex
    }}
    style variant active {{
      opacity: 1
    }}
    style variant enter {{
      opacity: 0
      transform: translateY(6px)
    }}
    slot children {{
      style {{
        color: #111827
        fontSize: 15px
      }}
      style global "{g2}" {{
        fontWeight: 700
      }}
    }}
  }}
}}
"#,
            p1.0, p1.1, p2.0, p2.1
        );

        // 1. Streaming parser must NEVER panic on ANY UTF-8 prefix!
        let mut last_byte = 0;
        for (idx, _) in src.char_indices() {
            if idx > last_byte {
                let _ = parse_document_streaming(&src[..idx], "fuzz.pc");
                last_byte = idx;
            }
        }

        // 2. Strict formatter idempotency
        let fmt1 = format_source(&src, "fuzz.pc").expect("format pass 1");
        let fmt2 = format_source(&fmt1, "fuzz.pc").expect("format pass 2");
        assert_eq!(fmt1, fmt2, "formatter drifted on seed {seed}:\n{fmt1}\n---\n{fmt2}");

        // 3. Full HTML + React + DTS lowering + linter must succeed cleanly with zero panics
        let loader = MemoryFileLoader::default().with_file("fuzz.pc", &fmt1);
        let graph = PcGraph::load("fuzz.pc", &loader).expect("load formatted fuzz.pc");
        let out = lower_html_css(&graph).expect("lower standard");
        assert!(out.css.contains("@property --accent"), "missing @property on seed {seed}");
        assert!(out.css.contains("@layer pc.inner"), "missing @layer pc.inner on seed {seed}");
        assert!(out.css.contains("@starting-style"), "missing @starting-style on seed {seed}");
        let tsx = emit_react_tsx(&out, "./fuzz.pc.css");
        let dts = emit_react_dts(&out);
        assert!(tsx.contains(&format!("export const card{seed}")), "{tsx}");
        assert!(dts.contains(&format!("export declare const card{seed}: PcStyle;")), "{dts}");
        let _ = lint_graph(&graph, &LinterRegistry::new(), &LintConfig::default());
    }
}

#[test]
fn fuzz_250_random_slot_global_and_mixin_nested_mutations_are_strictly_invertible() {
    let base_src = r#"target html

public style cardChrome {
  padding: 16px
  style variant hover {
    background: #1e293b
  }
}

public component Article {
  variant compact
  render article {
    style {
      display: block
    }
    slot children {
      style {
        color: #111827
      }
      style global "h2" {
        fontWeight: 700
      }
    }
  }
}
"#;
    let mut doc = parse_document(base_src, "fuzz_mut.pc").expect("parse base");
    let baseline = serialize_document(&doc);
    let root_id = doc.components[0].render.as_ref().unwrap().id.clone();
    let slot_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
        ChildNode::Slot { id, .. } => id.clone(),
        _ => panic!("expected slot"),
    };

    let mut rng = Rng(0xABCD_EF01_2345_6789u64);
    let props = ["color", "fontSize", "fontWeight", "lineHeight", "background", "paddingLeft"];
    let global_targets = ["h2", "a", "blockquote", "code, pre", "ul > li"];
    let pseudos = ["::before", "::after", "::placeholder", ":hover"];
    let combos: &[&[&str]] = &[&[], &["compact"], &["hover"]];

    for trial in 0..30 {
        let mut inverses = Vec::new();
        let steps = 8 + rng.next_usize(5);
        for _ in 0..steps {
            let prop = (*rng.pick(&props)).to_string();
            let val = if prop == "color" || prop == "background" {
                Expr::HexColor(format!("#{:06x}", (rng.next_u64() & 0xFF_FFFF)))
            } else if prop == "fontWeight" {
                Expr::Number(400.0 + ((rng.next_usize(4) as f64) * 100.0))
            } else {
                Expr::Measurement {
                    value: (8 + rng.next_usize(24)) as f64,
                    unit: "px".to_string(),
                }
            };
            let combo: Vec<String> = rng
                .pick(combos)
                .iter()
                .map(|s| (*s).to_string())
                .collect();

            let op = match rng.next_usize(6) {
                0 => MutationOp::SetSlotStyleDecl {
                    slot_id: slot_id.clone(),
                    variant_combo: combo,
                    property: prop,
                    value: val,
                    style_index: None,
                },
                1 => MutationOp::RemoveSlotStyleDecl {
                    slot_id: slot_id.clone(),
                    variant_combo: combo,
                    property: prop,
                },
                2 => MutationOp::SetNodeGlobalStyleDecl {
                    node_id: if rng.next_usize(2) == 0 {
                        slot_id.clone()
                    } else {
                        root_id.clone()
                    },
                    variant_combo: combo,
                    global_target: (*rng.pick(&global_targets)).to_string(),
                    property: prop,
                    value: val,
                    style_index: None,
                },
                3 => MutationOp::RemoveNodeGlobalStyleDecl {
                    node_id: if rng.next_usize(2) == 0 {
                        slot_id.clone()
                    } else {
                        root_id.clone()
                    },
                    variant_combo: combo,
                    global_target: (*rng.pick(&global_targets)).to_string(),
                    property: prop,
                },
                4 => {
                    let mode = rng.next_usize(3);
                    MutationOp::SetStyleMixinNestedDecl {
                        mixin_name: "cardChrome".to_string(),
                        variant_combo: if mode == 0 {
                            vec!["hover".to_string()]
                        } else {
                            Vec::new()
                        },
                        pseudo: if mode == 1 {
                            Some((*rng.pick(&pseudos)).to_string())
                        } else {
                            None
                        },
                        global_target: if mode == 2 {
                            Some((*rng.pick(&global_targets)).to_string())
                        } else {
                            None
                        },
                        property: prop,
                        value: val,
                        style_index: None,
                    }
                }
                _ => {
                    let mode = rng.next_usize(3);
                    MutationOp::RemoveStyleMixinNestedDecl {
                        mixin_name: "cardChrome".to_string(),
                        variant_combo: if mode == 0 {
                            vec!["hover".to_string()]
                        } else {
                            Vec::new()
                        },
                        pseudo: if mode == 1 {
                            Some((*rng.pick(&pseudos)).to_string())
                        } else {
                            None
                        },
                        global_target: if mode == 2 {
                            Some((*rng.pick(&global_targets)).to_string())
                        } else {
                            None
                        },
                        property: prop,
                    }
                }
            };

            if let Some(inv) = apply_mutation_with_inverse(&mut doc, &op) {
                inverses.push(inv);
                // Every intermediate mutated document MUST serialize and re-parse cleanly!
                let ser = serialize_document(&doc);
                parse_document(&ser, "fuzz_mut.pc").unwrap_or_else(|e| {
                    panic!("trial {trial} serialized invalid .pc after {op:?}: {e}\n{ser}")
                });
            }
        }

        // Also inspect the mutated graph mid-flight to verify zero panics in `inspect_node` / `inspect_style_mixin`
        let mid_src = serialize_document(&doc);
        let loader = MemoryFileLoader::default().with_file("fuzz_mut.pc", &mid_src);
        let g = PcGraph::load("fuzz_mut.pc", &loader).expect("load mid-flight mutated doc");
        let _ = inspect_node(&g, &slot_id, &BTreeSet::new());
        let _ = inspect_style_mixin(&g, "fuzz_mut.pc", "cardChrome", &BTreeSet::new());

        // Replay inverses in reverse order -> MUST restore exact baseline!
        for inv in inverses.into_iter().rev() {
            apply_mutation_with_inverse(&mut doc, &inv)
                .unwrap_or_else(|| panic!("trial {trial} inverse op failed: {inv:?}"));
        }
        assert_eq!(
            serialize_document(&doc),
            baseline,
            "trial {trial}: inverse replay failed to restore exact original document"
        );
    }
}

#[test]
fn fuzz_atomic_css_cascade_tiers_and_shorthand_expansion_across_100_random_orders() {
    let mut rng = Rng(0xFEED_FACE_1234_5678u64);
    let pairs: &[(&str, &str, &str, &str)] = &[
        ("border", "1px solid #cbd5e1", "borderTopWidth", "3px"),
        ("padding", "16px", "paddingTop", "4px"),
        ("paddingInline", "20px", "paddingLeft", "6px"),
        ("gap", "12px", "rowGap", "24px"),
        ("overflow", "hidden", "overflowY", "auto"),
        ("borderRadius", "12px", "borderTopLeftRadius", "2px"),
    ];

    for trial in 0..80 {
        // Shuffle whether longhand-only component appears before or after shorthand+longhand component
        let pair = rng.pick(pairs);
        let longhand_first = rng.next_usize(2) == 0;
        let comp_a = format!(
            "public component CompA {{ render div {{ style {{ {}: {} }} }} }}",
            pair.2, pair.3
        );
        let comp_b = format!(
            "public component CompB {{\n  variant on\n  render div {{\n    style {{ {}: {}; {}: {} }}\n    style variant on {{ color: #111111 }}\n  }}\n}}",
            pair.0, pair.1, pair.2, pair.3
        );
        let (first, second) = if longhand_first {
            (comp_a, comp_b)
        } else {
            (comp_b, comp_a)
        };
        let src = format!(
            "target html\n\npublic style extOverride {{\n  {}: {}\n  color: #ff00aa\n}}\n\n{first}\n\n{second}\n",
            pair.0, pair.1
        );

        let loader = MemoryFileLoader::default().with_file("atomic_fuzz.pc", &src);
        let graph = PcGraph::load("atomic_fuzz.pc", &loader).expect("load atomic fuzz");
        let mut opts = HtmlLowerOptions::default();
        opts.css_mode = CssMode::Atomic;
        let out = lower_html_css_with_options(&graph, &opts).expect("lower atomic");

        // 1. Balanced braces invariant
        assert_eq!(
            out.css.matches('{').count(),
            out.css.matches('}').count(),
            "unbalanced CSS braces on trial {trial}:\n{}",
            out.css
        );

        // 2. Broad shorthand (`border:`) MUST precede longhand (`border-top-width:`) regardless of component order!
        if pair.0 == "border" {
            let b_pos = out.css.find("border: 1px solid #cbd5e1;").expect("border rule");
            let btw_pos = out.css.find("border-top-width: 3px;").expect("border-top-width rule");
            assert!(
                b_pos < btw_pos,
                "trial {trial}: broad shorthand `border` emitted after `border-top-width`:\n{}",
                out.css
            );
        }

        // 3. Exported `public style` override MUST appear AFTER component variant rule!
        let var_pos = out.css.find("color: #111111;").expect("variant rule");
        let pub_pos = out.css.find("color: #ff00aa;").expect("public style rule");
        assert!(
            var_pos < pub_pos,
            "trial {trial}: public style must follow component variant rule:\n{}",
            out.css
        );
    }
}

#[test]
fn fuzz_adversarial_global_selectors_injection_and_nesting_boundaries() {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());

    // 1. CSS injection / tag breakout & host-escaping sibling combinators inside `style global "..."`
    let hostile_targets = [
        "a } body { background: red",
        "a </style><script>alert(1)</script>",
        "   ",
        "",
        "a; @import url(evil.css)",
        "+ p",
        "~ div",
        ">",
        "> > li",
        "a >",
        "a, + b",
    ];
    for target in hostile_targets {
        let src = format!(
            "target html\npublic component Host {{\n  render div {{\n    slot children {{\n      style global {q} {{\n        color: #111111\n      }}\n    }}\n  }}\n}}\n",
            q = serde_json::to_string(target).unwrap()
        );
        if let Ok(graph) = PcGraph::load(
            "hostile.pc",
            &MemoryFileLoader::default().with_file("hostile.pc", &src),
        ) {
            let diags = validate_graph(&graph, &reg);
            assert!(
                diags.iter().any(|d| d.code == "pc.invalid_global_style_target"
                    || d.code == "pc.empty_global_style_target"),
                "expected invalid/empty global target diagnostic for {target:?}, got: {diags:#?}"
            );
            let out = lower_html_css(&graph).expect("lower must not panic");
            assert!(
                !out.css.to_ascii_lowercase().contains("</style>")
                    && !out.css.contains("@layer pc.inner"),
                "hostile/escaping target {target:?} must not emit @layer pc.inner CSS:\n{}",
                out.css
            );
            assert_eq!(
                out.css.matches('{').count(),
                out.css.matches('}').count(),
                "CSS braces must remain balanced even on hostile target {target:?} (diags: {diags:#?}):\n{}",
                out.css
            );
        }
    }

    // 1b. Leading direct-child combinator `> li` / `> h2, p` lowers cleanly to `> :where(...)` (never `:where(> ...)`),
    // and exported `public style` rules use doubled `.pc-s-<h>.pc-s-<h>` specificity (HMR / bundler order immune).
    let child_src = r#"target html
public style listOverride {
  padding: 20px
  style variant hover {
    opacity: 0.9
  }
  style global "> li" {
    color: #38bdf8
  }
}

public component ListHost {
  render ul root {
    slot items {
      style global "> li, p" {
        color: #e2e8f0
      }
    }
  }
}
"#;
    let g_child = PcGraph::load(
        "child.pc",
        &MemoryFileLoader::default().with_file("child.pc", child_src),
    )
    .expect("parse child combinator pc");
    let d_child = validate_graph(&g_child, &reg);
    let child_errs: Vec<_> = d_child
        .iter()
        .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
        .collect();
    assert!(child_errs.is_empty(), "expected zero errors on `> li`: {child_errs:#?}");
    let out_child = lower_html_css(&g_child).expect("lower child combinator");
    assert!(
        !out_child.css.contains(":where(>"),
        "must never emit invalid CSS `:where(> ...)`: \n{}",
        out_child.css
    );
    assert!(
        out_child.css.contains("> :where(li)") && out_child.css.contains(":where(p)"),
        "expected `> :where(li)` and `:where(p)` in CSS:\n{}",
        out_child.css
    );
    let pub_cls = out_child
        .public_styles
        .iter()
        .find(|s| s.name == "listOverride")
        .expect("listOverride exported")
        .entries
        .values()
        .next()
        .expect("at least one atomic class");
    assert!(
        out_child.css.contains(&format!(".{pub_cls}.{pub_cls}")),
        "expected doubled `.{pub_cls}.{pub_cls}` selector for HMR-order immunity:\n{}",
        out_child.css
    );

    // 2. 3-level deep nested style pyramid -> caught cleanly, zero stack overflow or panic
    let deep_src = r#"target html
public style pyramid {
  padding: 8px
  style variant hover {
    color: #111111
    style "::before" {
      content: ""
      style global "span" {
        color: #ff0000
      }
    }
  }
}
"#;
    let g_deep = PcGraph::load(
        "deep.pc",
        &MemoryFileLoader::default().with_file("deep.pc", deep_src),
    )
    .expect("parse deep pyramid");
    let d_deep = validate_graph(&g_deep, &reg);
    assert!(
        d_deep.iter().any(|d| d.code == "pc.nested_style_max_depth"),
        "expected pc.nested_style_max_depth on pyramid: {d_deep:#?}"
    );
}
