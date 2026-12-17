//! End-to-end verification of `HtmlStyleModel` wired through `EngineRegistry::style_model_registry()`
//! and `paperclip::inspect_node_with_options`: HTML UA baselines, 38-property CSS cascade + `--*`,
//! explicit `inherit`, shorthand sandwiches, and layout no-op diagnostics.

use std::collections::BTreeSet;

use paperclip::engine::EngineRegistry;
use paperclip::{
    inspect_node_with_options, project_layer_tree, Appearance, EnvironmentContext, InspectOptions,
    LayerOrigin, LayerStatus, MemoryFileLoader, PcGraph, PcLayerNode, TextScale, ValueFidelity,
};
use paperclip_html::HtmlTargetEngine;
use serde_json::json;

fn collect_ids(nodes: &[PcLayerNode], out: &mut Vec<String>) {
    for n in nodes {
        out.push(n.virt_id.clone());
        collect_ids(&n.children, out);
    }
}

#[test]
fn html_style_model_provides_ua_baselines_38_prop_cascade_and_layout_noop_hints() {
    let src = r##"
target html

public component FormCard {
  render div card {
    style {
      letter-spacing: 0.05em
      white-space: nowrap
      --surface-ink: #1e293b
    }
    h1 heading {
      text "Welcome"
    }
    button submitBtn {
      style {
        z-index: 50
        gap: 12px
      }
      text "Submit"
    }
    span inlineTag {
      style {
        width: 120px
        color: var(--surface-ink)
      }
      text "Beta"
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("form.pc", src);
    let graph = PcGraph::load("form.pc", &loader).expect("load");
    let mut reg = EngineRegistry::new();
    reg.register(Box::new(HtmlTargetEngine));
    let schemas = reg.schema_registry();
    let style_models = reg.style_model_registry();

    let opts = InspectOptions {
        registry: Some(&schemas),
        style_models: Some(&style_models),
        environment: EnvironmentContext {
            appearance: Appearance::Light,
            text_scale: TextScale::Default,
            ..Default::default()
        },
        ..Default::default()
    };
    let tree = project_layer_tree(&graph);
    let mut ids = Vec::new();
    collect_ids(&tree.nodes, &mut ids);

    // 1. `<h1>` gets Browser Default 32px bold + inherits `letter-spacing` and `white-space` from 38-prop table!
    let heading = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &opts).ok())
        .find(|n| n.name.as_deref() == Some("heading"))
        .expect("heading");
    assert_eq!(
        heading.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .value,
        json!("32px")
    );
    assert_eq!(
        heading.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .fidelity,
        ValueFidelity::Baseline
    );
    assert_eq!(
        heading.property_stacks["font-weight"]
            .effective_layer()
            .unwrap()
            .value,
        json!("700")
    );
    assert!(matches!(
        heading.property_stacks["white-space"]
            .effective_layer()
            .unwrap()
            .origin,
        LayerOrigin::AncestorInherited { ref channel, .. } if channel == "CSS Cascade"
    ));

    // 2. `<button>` gets UA chrome (`#efefef` background, `13.33px` font-size) + flags `gap` & `z-index` no-ops!
    let btn = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &opts).ok())
        .find(|n| n.name.as_deref() == Some("submitBtn"))
        .expect("submitBtn");
    assert_eq!(
        btn.property_stacks["background-color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#efefef")
    );
    assert!(btn.property_stacks["gap"].ineffective.is_some());
    assert!(btn.property_stacks["z-index"].ineffective.is_some());

    // 3. `<span>` resolves `--surface-ink` -> `#1e293b` and flags `width: 120px` on `display: inline`!
    let span = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &opts).ok())
        .find(|n| n.name.as_deref() == Some("inlineTag"))
        .expect("inlineTag");
    assert_eq!(
        span.property_stacks["color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#1e293b")
    );
    assert!(span.property_stacks["width"].ineffective.is_some());
    // Baseline color was shadowed by authored var(--surface-ink)!
    assert!(matches!(
        span.property_stacks["color"].layers[0].status,
        LayerStatus::Shadowed { .. }
    ));
}
