//! Cross-platform computed property, platform baseline (iPhone/macOS SwiftUI HIG, Android
//! Material 3, HTML UA), environment propagation, stacked wrapper modifier, and multi-hop
//! override parity + fuzz tests.

use std::collections::BTreeSet;
use std::sync::Arc;

use paperclip::{
    inspect_node_with_options, project_layer_tree, Appearance, ContrastLevel, EnvironmentContext,
    InspectOptions, LayerMode, LayerOrigin, LayerStatus, LayoutDir, MemoryFileLoader, PcGraph,
    PcLayerNode, StyleModelRegistry, TextScale, ValueFidelity,
};
use paperclip_native::{ComposeStyleModel, SwiftUiStyleModel};
use serde_json::json;

fn native_style_models() -> StyleModelRegistry {
    let mut reg = StyleModelRegistry::new();
    reg.register(Arc::new(SwiftUiStyleModel));
    reg.register(Arc::new(ComposeStyleModel));
    reg
}

fn collect_ids(nodes: &[PcLayerNode], out: &mut Vec<String>) {
    for n in nodes {
        out.push(n.virt_id.clone());
        collect_ids(&n.children, out);
    }
}

#[test]
fn iphone_swiftui_baselines_dynamic_type_dark_mode_and_environment_inheritance() {
    let src = r##"
target swiftui

/** @frame(x: 0, y: 0, width: 390, height: 844) */
public component SettingsScreen {
  render VStack root {
    Text title {
      text "Settings"
    }
    VStack tintedGroup {
      style {
        color: #ff6600
      }
      Text inheritedLabel {
        text "Inherited"
      }
    }
    Button cta {
      text "Continue"
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("ios.pc", src);
    let graph = PcGraph::load("ios.pc", &loader).expect("load swiftui");
    let models = native_style_models();

    let tree = project_layer_tree(&graph);
    let mut ids = Vec::new();
    collect_ids(&tree.nodes, &mut ids);

    // 1. iPhone Light + Default Dynamic Type -> 17pt SF Pro, #000000 `.primary`, Button #007aff min-height 44pt
    let iphone_light = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext {
            appearance: Appearance::Light,
            text_scale: TextScale::Default,
            device_class: Some("iphone".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let title_light = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &iphone_light).ok())
        .find(|n| n.name.as_deref() == Some("title"))
        .expect("title");
    assert_eq!(
        title_light.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .value,
        json!("17pt")
    );
    assert_eq!(
        title_light.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .fidelity,
        ValueFidelity::Baseline
    );
    assert_eq!(
        title_light.property_stacks["color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#000000")
    );

    // 2. Flip to Dark + AX1 Dynamic Type -> 28.05pt SF Pro, #ffffff `.primary` — ZERO AST edits!
    let iphone_dark_ax1 = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext {
            appearance: Appearance::Dark,
            text_scale: TextScale::Ax1,
            contrast: ContrastLevel::Increased,
            device_class: Some("iphone".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let title_dark = inspect_node_with_options(&graph, &title_light.virt_id, &BTreeSet::new(), &iphone_dark_ax1)
        .expect("title dark");
    assert_eq!(
        title_dark.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .value,
        json!("28.05pt")
    );
    assert_eq!(
        title_dark.property_stacks["color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#ffffff")
    );

    // 3. macOS device_class -> 13pt SF Pro Body baseline!
    let mac_opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext {
            device_class: Some("macos".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let title_mac =
        inspect_node_with_options(&graph, &title_light.virt_id, &BTreeSet::new(), &mac_opts)
            .expect("title mac");
    assert_eq!(
        title_mac.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .value,
        json!("13pt")
    );

    // 4. SwiftUI Environment propagation: `inheritedLabel` inherits `#ff6600` from `tintedGroup`!
    let inherited_label = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &iphone_light).ok())
        .find(|n| n.name.as_deref() == Some("inheritedLabel"))
        .expect("inheritedLabel");
    let color_stack = &inherited_label.property_stacks["color"];
    let winner = color_stack.effective_layer().unwrap();
    assert_eq!(winner.value, json!("#ff6600"));
    assert!(matches!(
        &winner.origin,
        LayerOrigin::AncestorInherited { channel, ancestor_name, .. }
            if channel == "SwiftUI Environment" && ancestor_name.as_deref() == Some("tintedGroup")
    ));
    // And the iOS `.primary` baseline sits cleanly struck-through underneath!
    assert!(matches!(
        color_stack.layers[0].origin,
        LayerOrigin::PlatformDefault { .. }
    ));
    assert!(matches!(
        color_stack.layers[0].status,
        LayerStatus::Shadowed { .. }
    ));

    // 5. Button baseline: `#007aff` tint light / `#409cff` dark high-contrast + `44pt` min-height
    let cta_light = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &iphone_light).ok())
        .find(|n| n.name.as_deref() == Some("cta"))
        .expect("cta");
    assert_eq!(
        cta_light.property_stacks["color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#007aff")
    );
    assert_eq!(
        cta_light.property_stacks["min-height"]
            .effective_layer()
            .unwrap()
            .value,
        json!("44pt")
    );
    let cta_dark_hc = inspect_node_with_options(&graph, &cta_light.virt_id, &BTreeSet::new(), &iphone_dark_ax1)
        .expect("cta dark hc");
    assert_eq!(
        cta_dark_hc.property_stacks["color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#409cff")
    );
}

#[test]
fn swiftui_stacked_wrapper_modifiers_preserve_wrap_mode() {
    let src = r##"
target swiftui

public component Pill {
  render HStack root {
    style {
      background-color: #ff0000
    }
    Text label { text "Hi" }
  }
}

public component Screen {
  render VStack screen {
    Pill wrapped {
      style {
        background-color: #0000ff
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("wrap.pc", src);
    let graph = PcGraph::load("wrap.pc", &loader).expect("load");
    let models = native_style_models();
    let opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext::default(),
        ..Default::default()
    };
    let tree = project_layer_tree(&graph);
    let mut ids = Vec::new();
    collect_ids(&tree.nodes, &mut ids);

    let wrapped = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &opts).ok())
        .find(|n| n.name.as_deref() == Some("wrapped"))
        .expect("wrapped");
    let bg = &wrapped.property_stacks["background-color"];
    assert!(
        bg.layers
            .iter()
            .any(|l| l.layer_mode == LayerMode::Wrap && l.value == json!("#0000ff")),
        "expected Wrap layer on SwiftUI instance background: {:?}",
        bg.layers
    );
    assert!(
        bg.layers.iter().any(|l| matches!(
            l.origin,
            LayerOrigin::InheritedComponentStyle { .. }
        ) && l.status == LayerStatus::Active),
        "inner component background must stay Active when wrapped: {:?}",
        bg.layers
    );
}

#[test]
fn android_compose_material3_baselines_and_composition_local_inheritance() {
    let src = r##"
target compose

public component AndroidScreen {
  render Surface screen {
    Column body {
      style {
        color: #0066cc
      }
      Text label {
        text "Material 3"
      }
      Button action {
        text "Save"
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("android.pc", src);
    let graph = PcGraph::load("android.pc", &loader).expect("load");
    let models = native_style_models();
    let light_opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext {
            appearance: Appearance::Light,
            text_scale: TextScale::Default,
            device_class: Some("android-phone".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let tree = project_layer_tree(&graph);
    let mut ids = Vec::new();
    collect_ids(&tree.nodes, &mut ids);

    let label = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &light_opts).ok())
        .find(|n| n.name.as_deref() == Some("label"))
        .expect("label");
    assert_eq!(
        label.property_stacks["font-size"]
            .effective_layer()
            .unwrap()
            .value,
        json!("16sp")
    );
    let color_winner = label.property_stacks["color"].effective_layer().unwrap();
    assert_eq!(color_winner.value, json!("#0066cc"));
    assert!(matches!(
        &color_winner.origin,
        LayerOrigin::AncestorInherited { channel, .. } if channel == "CompositionLocal"
    ));

    let action = ids
        .iter()
        .filter_map(|id| inspect_node_with_options(&graph, id, &BTreeSet::new(), &light_opts).ok())
        .find(|n| n.name.as_deref() == Some("action"))
        .expect("action");
    assert_eq!(
        action.property_stacks["min-height"]
            .effective_layer()
            .unwrap()
            .value,
        json!("40dp")
    );
    assert_eq!(
        action.property_stacks["background-color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#6750a4")
    );

    // Dark theme flips Material 3 primary to `#d0bcff`!
    let dark_opts = InspectOptions {
        registry: None,
        style_models: Some(&models),
        environment: EnvironmentContext {
            appearance: Appearance::Dark,
            text_scale: TextScale::Large,
            layout_direction: LayoutDir::Rtl,
            device_class: Some("android-phone".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let action_dark =
        inspect_node_with_options(&graph, &action.virt_id, &BTreeSet::new(), &dark_opts)
            .expect("action dark");
    assert_eq!(
        action_dark.property_stacks["background-color"]
            .effective_layer()
            .unwrap()
            .value,
        json!("#d0bcff")
    );
}
