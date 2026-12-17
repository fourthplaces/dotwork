//! Adversarial regression + 250-seed property-based fuzz suite for `paperclip::provenance`,
//! `paperclip::overrides::ScopedOverride`, and `paperclip::inspect::inspect_node_with_options`.
//!
//! Actively tries to break:
//! 1. Multi-hop N-level nested override forwarding & outer-wins precedence (`Page > Hero > Card > Badge`)
//! 2. Variant-flip causality inside overrides (`override hero.btn { variant danger }`)
//! 3. Shorthand ↔ longhand sandwiches (`padding` -> `padding-left` -> `padding`)
//! 4. Explicit `inherit` bridging on non-inheritable properties & CSS `--*` custom property cascade
//! 5. `!important` precedence inversion & pseudo-element isolation (`::placeholder`, `::before`)
//! 6. Diamond & cyclic mixin `extends` graphs
//! 7. Dormant/inactive variant, mode, and `select(...)` platform branch capture
//! 8. Inherited source deduplication & `@frame` viewport auto-matching
//! 9. Exact parity between `InspectedNode.styles`, `InspectedNode.property_stacks`, and `eval::evaluate_component`

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use paperclip::{
    evaluate_component, inspect_node_with_options, make_virt_id, normalize_prop_key,
    project_layer_tree, Appearance, BaselineProp, ChildNode, ContrastLevel, ElementNode,
    EnvironmentContext, EvalContext, InactiveReason, IneffectiveHint, InspectOptions,
    InspectedNode, LayerMode, LayerOrigin, LayerStatus, LayoutDir, MemoryFileLoader, OriginCause,
    PcGraph, PcLayerNode, PropertyStack, StyleModelRegistry, TargetStyleModel, TextScale,
};
use serde_json::{json, Value};

/// Minimal test TargetStyleModel matching CSS semantics (kept self-contained in `paperclip` tests
/// so `paperclip` core never depends on `paperclip-html`).
struct TestCssModel;

impl TargetStyleModel for TestCssModel {
    fn target_id(&self) -> &str {
        "html"
    }

    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]) {
        (
            "CSS Cascade",
            &[
                "color",
                "font-family",
                "font-size",
                "font-weight",
                "line-height",
                "letter-spacing",
                "text-align",
                "visibility",
                "cursor",
                "direction",
            ],
        )
    }

    fn cascades_custom_vars(&self) -> bool {
        true
    }

    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])] {
        &[
            (
                "padding",
                &[
                    "padding-top",
                    "padding-right",
                    "padding-bottom",
                    "padding-left",
                ],
            ),
            (
                "margin",
                &["margin-top", "margin-right", "margin-bottom", "margin-left"],
            ),
            ("border", &["border-width", "border-style", "border-color"]),
            (
                "font",
                &[
                    "font-family",
                    "font-size",
                    "font-weight",
                    "line-height",
                    "letter-spacing",
                ],
            ),
            ("background", &["background-color", "background-image"]),
        ]
    }

    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        _args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp> {
        let ink = if env.appearance == Appearance::Dark {
            "#ffffff"
        } else {
            "#000000"
        };
        let mut out = vec![BaselineProp {
            name: "color".into(),
            value: json!(ink),
            platform: "html".into(),
            label: format!("Browser Default (<{tag}>)"),
            raw_expr: None,
        }];
        if tag == "div" {
            out.push(BaselineProp {
                name: "display".into(),
                value: json!("block"),
                platform: "html".into(),
                label: "Browser Default (<div>)".into(),
                raw_expr: None,
            });
            out.push(BaselineProp {
                name: "position".into(),
                value: json!("static"),
                platform: "html".into(),
                label: "Browser Default (<div>)".into(),
                raw_expr: None,
            });
        }
        out
    }

    fn check_ineffective(
        &self,
        prop: &str,
        node_props: &BTreeMap<String, Value>,
        _parent_props: &BTreeMap<String, Value>,
    ) -> Option<IneffectiveHint> {
        let display = node_props
            .get("display")
            .and_then(Value::as_str)
            .unwrap_or("block");
        if prop == "gap" && display != "flex" && display != "grid" {
            return Some(IneffectiveHint {
                code: "test.gapRequiresFlex".into(),
                message: "gap requires flex or grid".into(),
                suggested_fix: Some("display: flex".into()),
            });
        }
        None
    }
}

fn test_models() -> StyleModelRegistry {
    let mut reg = StyleModelRegistry::new();
    reg.register(Arc::new(TestCssModel));
    reg
}

fn collect_all_virt_ids(nodes: &[PcLayerNode], out: &mut Vec<String>) {
    for n in nodes {
        out.push(n.virt_id.clone());
        collect_all_virt_ids(&n.children, out);
    }
}

/// Assert EVERY structural and semantic invariant on an `InspectedNode`!
fn assert_node_invariants(node: &InspectedNode, context: &str) {
    // 1. JSON round-trip must be lossless
    let encoded = serde_json::to_value(node).expect("serialize InspectedNode");
    let decoded: InspectedNode =
        serde_json::from_value(encoded).expect("deserialize InspectedNode");
    assert_eq!(node, &decoded, "[{context}] JSON round-trip mismatch");

    // 2. Every property stack satisfies strict layer-graph invariants
    for (prop, stack) in &node.property_stacks {
        assert_stack_invariants(prop, stack, context);
    }
    for (pseudo, pmap) in &node.pseudo_property_stacks {
        for (prop, stack) in pmap {
            assert_stack_invariants(&format!("{pseudo}::{prop}"), stack, context);
        }
    }

    // 3. Winner parity: every authored style in `node.styles` exists in `node.property_stacks`
    //    and has a non-empty winning layer (unless `!important` or `inherit` intentionally refined it!)
    for (raw_k, ev) in &node.styles {
        let norm = normalize_prop_key(raw_k);
        let stack = node.property_stacks.get(&norm).unwrap_or_else(|| {
            panic!("[{context}] missing PropertyStack for style `{raw_k}` (norm `{norm}`)")
        });
        let eff = stack.effective_layer().unwrap_or_else(|| {
            panic!("[{context}] PropertyStack `{norm}` has no winning effective_layer")
        });
        // If no `!important`, no `inherit`, no `var(--*)`, and no shorthand-over-longhand shadow,
        // `PropertyStack`'s winning value MUST equal `InspectedNode.styles`'s value!
        let has_special = stack.layers.iter().any(|l| {
            l.important
                || matches!(l.status, LayerStatus::BridgedInherit { .. })
                || l.raw_expr
                    .as_deref()
                    .is_some_and(|r| r.contains("var(--") || r.contains("padding:") || r.contains("margin:"))
        }) || !stack.partial_channels.is_empty()
            || node
                .property_stacks
                .values()
                .any(|s| s.partial_channels.contains_key(&norm));
        if !has_special {
            assert_eq!(
                eff.value, ev.value,
                "[{context}] winner value mismatch for `{norm}`: stack={:?} vs styles={:?}",
                eff.value, ev.value
            );
        }
    }
}

fn assert_stack_invariants(prop: &str, stack: &PropertyStack, context: &str) {
    let n = stack.layers.len();
    let mut seen_dedup: BTreeSet<String> = BTreeSet::new();
    let mut active_full_replace_count = 0usize;

    for (idx, layer) in stack.layers.iter().enumerate() {
        // Dedup invariant
        if let Some(dk) = layer.origin.dedup_key() {
            assert!(
                seen_dedup.insert(dk.clone()),
                "[{context}] duplicate inherited source `{dk}` on `{prop}`"
            );
        }

        // Shadow pointer bounds & acyclicity invariant
        match &layer.status {
            LayerStatus::Shadowed { by } => {
                assert!(
                    *by < n && *by != idx,
                    "[{context}] invalid Shadowed {{ by: {by} }} at idx {idx} (len {n}) on `{prop}`"
                );
                // Follow shadow chain to ensure strictly acyclic termination
                let mut cur = *by;
                let mut hops = 0;
                while let LayerStatus::Shadowed { by: next } = stack.layers[cur].status {
                    assert!(
                        next < n && hops < n,
                        "[{context}] cyclic shadow pointer on `{prop}`"
                    );
                    cur = next;
                    hops += 1;
                }
            }
            LayerStatus::BridgedInherit { source_layer } => {
                assert!(
                    *source_layer < idx,
                    "[{context}] BridgedInherit source_layer {source_layer} >= idx {idx} on `{prop}`"
                );
            }
            LayerStatus::Active => {
                if layer.layer_mode == LayerMode::Replace && layer.channel.is_none() {
                    active_full_replace_count += 1;
                }
            }
            LayerStatus::PartiallyShadowed { by_channels } => {
                assert!(
                    !by_channels.is_empty(),
                    "[{context}] PartiallyShadowed with empty by_channels on `{prop}`"
                );
            }
        }
    }

    assert!(
        active_full_replace_count <= 1,
        "[{context}] multiple full Replace Active layers ({active_full_replace_count}) on `{prop}`: {:?}",
        stack.layers
    );

    // Every `partial_channels` target index must be strictly in bounds
    for (ch, &target_idx) in &stack.partial_channels {
        assert!(
            target_idx < n,
            "[{context}] partial_channels[{ch}] = {target_idx} out of bounds (len {n}) on `{prop}`"
        );
    }

    // If any layer exists, there MUST be a winning effective_layer!
    if !stack.layers.is_empty() {
        assert!(
            stack.effective_layer().is_some(),
            "[{context}] non-empty stack `{prop}` has no effective_layer: {:?}",
            stack.layers
        );
    }
}

fn find_el_id_by_name(el: &ElementNode, name: &str) -> Option<String> {
    if el.name.as_deref() == Some(name) {
        return Some(el.id.clone());
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(ce) => {
                if let Some(found) = find_el_id_by_name(ce, name) {
                    return Some(found);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(ce) = sub {
                        if let Some(found) = find_el_id_by_name(ce, name) {
                            return Some(found);
                        }
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
    None
}

fn comp_el_id(graph: &PcGraph, comp_name: &str, el_name: &str) -> String {
    let doc = graph.entry_doc().expect("entry doc");
    let comp = doc
        .components
        .iter()
        .find(|c| c.name == comp_name)
        .expect("comp");
    find_el_id_by_name(comp.render.as_ref().expect("render"), el_name).expect("el_name")
}

#[test]
fn three_hop_nested_overrides_preserve_full_chain_and_match_eval_parity() {
    let src = r##"
target html

public component Badge {
  variant active
  render span pill {
    style {
      color: #6b7280
    }
    style variant active {
      color: #818cf8
    }
    text "0"
  }
}

public component MetricCard {
  render div card {
    Badge status {
      override pill {
        style {
          color: #f59e0b
        }
      }
    }
  }
}

public component DashboardHero {
  render section hero {
    MetricCard primary {
      override status.pill {
        style {
          color: #10b981
        }
      }
    }
  }
}

public component OverviewPage {
  render main page {
    DashboardHero topHero {
      override primary.status.pill {
        style {
          color: #ff3b30
        }
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("app.pc", src);
    let graph = PcGraph::load("app.pc", &loader).expect("load");
    let models = test_models();
    let opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext::default(),
        ..Default::default()
    };

    // Build canonical drilled-in `virt_id` for `OverviewPage -> topHero -> primary -> status`!
    // (`Badge` renders `span pill` as its root, so `status` IS `pill` at that instance!)
    let top_hero_id = comp_el_id(&graph, "OverviewPage", "topHero");
    let primary_id = comp_el_id(&graph, "DashboardHero", "primary");
    let status_id = comp_el_id(&graph, "MetricCard", "status");
    let status_virt = make_virt_id(&status_id, &[top_hero_id, primary_id]);

    let pill = inspect_node_with_options(&graph, &status_virt, &BTreeSet::new(), &opts)
        .expect("inspect 3-hop nested status/pill");
    assert_node_invariants(&pill, &status_virt);

    // 1. Must win with OverviewPage's `#ff3b30` (fixing the old `inspect.rs:517` multi-hop drop!)
    let color_stack = pill.property_stacks.get("color").expect("color stack");
    assert_eq!(color_stack.effective_layer().unwrap().value, json!("#ff3b30"));
    assert_eq!(pill.styles["color"].value, json!("#ff3b30"));

    // 2. Must preserve ALL 3 override layers in exact lowest -> highest precedence order:
    //    Badge Base -> MetricCard override -> DashboardHero override -> OverviewPage override!
    let override_layers: Vec<_> = color_stack
        .layers
        .iter()
        .filter_map(|l| match &l.origin {
            LayerOrigin::Override {
                author_component,
                original_path,
                ..
            } => Some((
                author_component.as_deref().unwrap_or(""),
                original_path.join("."),
                l.value.as_str().unwrap_or(""),
                matches!(l.status, LayerStatus::Active),
            )),
            _ => None,
        })
        .collect();

    assert_eq!(
        override_layers,
        vec![
            ("MetricCard", "pill".to_string(), "#f59e0b", false),
            ("DashboardHero", "status.pill".to_string(), "#10b981", false),
            ("OverviewPage", "primary.status.pill".to_string(), "#ff3b30", true),
        ]
    );

    // 3. Inactive `variant active` on Badge MUST be captured in `inactive[]` without clobbering!
    assert!(
        color_stack
            .inactive
            .iter()
            .any(|i| matches!(&i.reason, InactiveReason::VariantOff { combos } if combos.iter().any(|c| c.contains(&"active".to_string())))),
        "expected inactive `active` variant in color_stack.inactive: {:?}",
        color_stack.inactive
    );

    // 4. Cross-check parity with `eval::evaluate_component("OverviewPage")`!
    let eval_tree =
        evaluate_component(&graph, Some("app.pc"), "OverviewPage", &EvalContext::default())
            .expect("eval OverviewPage");
    fn find_by_name<'a>(n: &'a paperclip::EvaluatedNode, name: &str) -> Option<&'a paperclip::EvaluatedNode> {
        if n.name.as_deref() == Some(name) {
            return Some(n);
        }
        for c in &n.children {
            if let Some(found) = find_by_name(c, name) {
                return Some(found);
            }
        }
        None
    }
    let eval_pill = find_by_name(&eval_tree, "pill").expect("eval pill");
    assert_eq!(eval_pill.styles["color"].value, pill.styles["color"].value);
}

#[test]
fn variant_flip_inside_override_attaches_override_variant_cause() {
    let src2 = r##"
target html

public component ActionButton {
  variant danger
  render button root {
    style {
      background-color: #2563eb
    }
    style variant danger {
      background-color: #dc2626
    }
    text "Go"
  }
}

public component Toolbar {
  render div bar {
    ActionButton cta
  }
}

public component Page {
  render div screen {
    Toolbar bar {
      override cta {
        variant danger
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("page.pc", src2);
    let graph = PcGraph::load("page.pc", &loader).expect("load");
    let models = test_models();
    let opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext::default(),
        ..Default::default()
    };
    let bar_id = comp_el_id(&graph, "Page", "bar");
    let cta_id = comp_el_id(&graph, "Toolbar", "cta");
    let cta_virt = make_virt_id(&cta_id, &[bar_id]);

    let cta_insp = inspect_node_with_options(&graph, &cta_virt, &BTreeSet::new(), &opts)
        .expect("inspect nested cta inside Page -> bar");
    assert_node_invariants(&cta_insp, "cta");

    let bg = cta_insp
        .property_stacks
        .get("background-color")
        .expect("bg stack");
    let winner = bg.effective_layer().expect("winner");
    assert_eq!(winner.value, json!("#dc2626"));
    assert!(
        matches!(
            &winner.caused_by,
            Some(OriginCause::OverrideVariant { variant, author_component, .. })
                if variant == "danger" && author_component.as_deref() == Some("Page")
        ),
        "expected OverrideVariant cause from Page, got: {:?}",
        winner.caused_by
    );
}

#[test]
fn explicit_inherit_custom_vars_pseudo_isolation_select_and_ineffective_hints() {
    let src = r##"
target html

public component ThemeDemo {
  render div outer {
    style {
      --brand: #00aa88
      border-radius: 14px
      color: #112233
    }
    div inner {
      style {
        border-radius: inherit
        color: var(--brand)
        gap: 12px
        background-color: select(swiftui: #ff00ff, compose: #00ff00, html: #ffffff, fallback: #eeeeee)
      }
      style "::placeholder" {
        color: #999999
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("demo.pc", src);
    let graph = PcGraph::load("demo.pc", &loader).expect("load");
    let models = test_models();
    let opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext::default(),
        ..Default::default()
    };
    let tree = project_layer_tree(&graph);
    let mut ids = Vec::new();
    collect_all_virt_ids(&tree.nodes, &mut ids);

    let inner = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &opts).ok())
        .find(|n| n.name.as_deref() == Some("inner"))
        .expect("found inner");
    assert_node_invariants(&inner, "inner");

    // 1. Explicit `border-radius: inherit` bridges outer's `14px` (even though border-radius is non-inheritable!)
    let radius = inner.property_stacks.get("border-radius").expect("radius");
    assert_eq!(radius.effective_layer().unwrap().value, json!(14));
    assert_eq!(radius.effective_layer().unwrap().raw_expr.as_deref(), Some("14px"));
    assert!(radius
        .layers
        .iter()
        .any(|l| matches!(l.status, LayerStatus::BridgedInherit { .. })));

    // 2. CSS custom property `--brand` cascades from `outer` and resolves `var(--brand)` -> `#00aa88`!
    let color = inner.property_stacks.get("color").expect("color");
    assert_eq!(color.effective_layer().unwrap().value, json!("#00aa88"));

    // 3. `::placeholder` is strictly isolated in `pseudo_property_stacks` (does NOT overwrite main `color`!)
    let ph_color = &inner.pseudo_property_stacks["::placeholder"]["color"];
    assert_eq!(ph_color.effective_layer().unwrap().value, json!("#999999"));
    assert!(color
        .inactive
        .iter()
        .any(|i| matches!(&i.reason, InactiveReason::Pseudo { pseudo } if pseudo == "::placeholder")));

    // 4. `select(swiftui: ..., compose: ..., html: ...)` records inactive `swiftui` and `compose` branches!
    let bg = inner.property_stacks.get("background-color").expect("bg");
    assert_eq!(bg.effective_layer().unwrap().value, json!("#ffffff"));
    let platforms: BTreeSet<String> = bg
        .inactive
        .iter()
        .filter_map(|i| match &i.reason {
            InactiveReason::PlatformBranch { platform } => Some(platform.clone()),
            _ => None,
        })
        .collect();
    assert!(platforms.contains("swiftui"));
    assert!(platforms.contains("compose"));

    // 5. `gap: 12px` on `display: block` div emits pure static ineffective hint!
    let gap = inner.property_stacks.get("gap").expect("gap");
    assert!(gap.ineffective.is_some(), "expected ineffective hint for gap on block div");
}

// ── Deterministic PRNG Fuzz Harness (250 seeded adversarial graphs!) ─────────

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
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
            (self.next() as usize) % max
        }
    }
    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        &slice[self.range(slice.len())]
    }
    fn coin(&mut self, pct: usize) -> bool {
        self.range(100) < pct
    }
}

#[test]
fn fuzz_250_random_multi_hop_graphs_never_panic_and_satisfy_all_invariants() {
    let colors = [
        "#111111", "#ff3b30", "#007aff", "#34c759", "#f59e0b", "#818cf8", "#ec4899", "inherit",
        "var(--accent)",
    ];
    let paddings = ["4px", "8px", "12px", "16px", "24px", "32px"];
    let displays = ["block", "flex", "grid", "inline"];
    let models = test_models();

    for seed in 1u64..=500 {
        let mut rng = XorShift64(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1));
        let mut src = String::from("target html\n\n");

        // 1. Generate diamond mixins (and occasionally cyclic mixins to test cycle safety!)
        let c_a = *rng.pick(&colors[..7]);
        let c_b = *rng.pick(&colors[..7]);
        let p_a = *rng.pick(&paddings);
        let p_b = *rng.pick(&paddings);
        src.push_str(&format!(
            "public style mixA {{\n  color: {c_a}\n  padding: {p_a}\n}}\n"
        ));
        if rng.coin(15) {
            // Deliberate cycle between mixB and mixC!
            src.push_str(&format!(
                "public style mixB extends mixA, mixC {{\n  padding-left: {p_b}\n}}\n"
            ));
            src.push_str(&format!(
                "public style mixC extends mixA, mixB {{\n  color: {c_b}\n}}\n"
            ));
        } else {
            src.push_str(&format!(
                "public style mixB extends mixA {{\n  padding-left: {p_b}\n}}\n"
            ));
            src.push_str(&format!(
                "public style mixC extends mixA {{\n  color: {c_b}\n}}\n"
            ));
        }

        // 2. Leaf component `Leaf` with variants, mixins, pseudo, select, and optional `!important`
        let leaf_c = *rng.pick(&colors);
        let leaf_v_c = *rng.pick(&colors[..7]);
        let leaf_pad = *rng.pick(&paddings);
        let leaf_disp = *rng.pick(&displays);
        let leaf_c_expr = if rng.coin(20) && leaf_c.starts_with('#') {
            format!("\"{leaf_c} !important\"")
        } else {
            leaf_c.to_string()
        };
        src.push_str(&format!(
            r#"
public component Leaf {{
  variant active
  variant compact
  render div leafEl {{
    style extends mixB, mixC {{
      display: {leaf_disp}
      color: {leaf_c_expr}
      padding-right: {leaf_pad}
      gap: 8px
      background-color: select(swiftui: #123456, compose: #654321, html: #fafafa)
    }}
    style variant active {{
      color: {leaf_v_c}
    }}
    style variant active + compact {{
      padding: 4px
    }}
    style "::placeholder" {{
      color: #888888
    }}
    text label "hi"
  }}
}}
"#
        ));

        // 3. Intermediate wrapper chain `Wrap1 -> Wrap2 -> Root` with random overrides & variant flips
        let w1_c = *rng.pick(&colors[..7]);
        let w1_pad = *rng.pick(&paddings);
        let w1_ov = if rng.coin(75) {
            format!(
                "      override leafEl {{\n        style {{\n          color: {w1_c}\n          padding: {w1_pad}\n        }}\n      }}\n"
            )
        } else {
            String::new()
        };
        let w1_var = if rng.coin(40) { "        variant active\n" } else { "" };
        src.push_str(&format!(
            r#"
public component Wrap1 {{
  render div w1Box {{
    style {{
      --accent: {c_a}
      color: {c_b}
      border-radius: 10px
    }}
    Leaf leafInst {{
      override leafInst {{
{w1_var}      }}
{w1_ov}    }}
  }}
}}
"#
        ));

        let w2_c = *rng.pick(&colors[..7]);
        let w2_pad_l = *rng.pick(&paddings);
        let w2_ov = if rng.coin(70) {
            format!(
                "      override leafInst.leafEl {{\n        style {{\n          color: {w2_c}\n          padding-left: {w2_pad_l}\n        }}\n        style variant compact {{\n          color: #9900ff\n        }}\n      }}\n"
            )
        } else {
            String::new()
        };
        let w2_flip = if rng.coin(45) {
            "      override leafInst {\n        variant active\n      }\n"
        } else {
            ""
        };
        src.push_str(&format!(
            r#"
/** @frame(x: 0, y: 0, width: {frame_w}, height: 844) */
public component Root {{
  render main rootBox {{
    style {{
      --accent: {c_b}
    }}
    Wrap1 w1Inst {{
{w2_flip}{w2_ov}    }}
  }}
}}
"#,
            frame_w = if rng.coin(50) { 390 } else { 1440 }
        ));

        let loader = MemoryFileLoader::default().with_file("fuzz.pc", &src);
        let graph = PcGraph::load("fuzz.pc", &loader)
            .unwrap_or_else(|e| panic!("[seed {seed}] failed to parse generated graph: {e}\n{src}"));

        let mut active_variants = BTreeSet::new();
        if rng.coin(50) {
            active_variants.insert("active".to_string());
        }
        if rng.coin(50) {
            active_variants.insert("compact".to_string());
        }
        let env = EnvironmentContext {
            appearance: if rng.coin(50) {
                Appearance::Dark
            } else {
                Appearance::Light
            },
            text_scale: *rng.pick(&[
                TextScale::Small,
                TextScale::Default,
                TextScale::Large,
                TextScale::Ax1,
                TextScale::Ax3,
            ]),
            contrast: if rng.coin(30) {
                ContrastLevel::Increased
            } else {
                ContrastLevel::Standard
            },
            reduced_motion: rng.coin(25),
            reduced_transparency: rng.coin(25),
            layout_direction: if rng.coin(20) {
                LayoutDir::Rtl
            } else {
                LayoutDir::Ltr
            },
            device_class: Some("web".into()),
            viewport_size: None,
            theme_seed: None,
        };
        let opts = InspectOptions {
            registry: None,
            style_models: Some(&models),
            environment: env,
            ..Default::default()
        };

        let tree = project_layer_tree(&graph);
        let mut all_ids = Vec::new();
        collect_all_virt_ids(&tree.nodes, &mut all_ids);
        // Also inspect the deeply drilled-in `Root -> w1Inst -> leafInst` shadow instance!
        let w1_inst_id = comp_el_id(&graph, "Root", "w1Inst");
        let leaf_inst_id = comp_el_id(&graph, "Wrap1", "leafInst");
        all_ids.push(make_virt_id(&leaf_inst_id, &[w1_inst_id]));
        assert!(!all_ids.is_empty(), "[seed {seed}] empty layer tree");

        for vid in &all_ids {
            let insp = inspect_node_with_options(&graph, vid, &active_variants, &opts)
                .unwrap_or_else(|e| panic!("[seed {seed}] inspect failed for `{vid}`: {e}"));
            assert_node_invariants(&insp, &format!("seed={seed} virt_id={vid}"));
        }
    }
}
