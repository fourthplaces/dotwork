//! [`PaperclipTargetEngine`] implementation for `target swiftui` (Apple Swift 6 + SwiftUI).
//!
//! Pure, target-agnostic, zero-I/O: compiles any `target swiftui` [`PcGraph`] into Swift 6
//! source, previewable component metadata, and a normalized [`RenderedNode`] outline tree
//! matching the `.dwTrackRect("<source_id>")` handles used by `Surface::Native`.

use std::collections::BTreeMap;
use std::sync::Arc;

use paperclip::ast::{ChildNode, DocComment, ElementNode, Expr};
use paperclip::engine::{
    ClockModel, EngineCapabilities, EngineCompileContext, EngineCompileOutput,
    EngineCompositionCapabilities, EngineInteractionCapabilities, EngineModeSpec,
    EngineSurfaceKind, PaperclipTargetEngine, RenderedNode,
};
use paperclip::{PcGraph, TargetSchema, TargetSchemaRegistry, TargetStyleModel};
use serde_json::{json, Value};

fn collect_literal_text_node_ids(graph: &PcGraph) -> Vec<String> {
    fn walk(el: &ElementNode, out: &mut Vec<String>) {
        if el.children.len() == 1 {
            if let ChildNode::Text {
                id,
                value: Expr::Str(_),
                ..
            } = &el.children[0]
            {
                if !el.id.is_empty() {
                    out.push(el.id.clone());
                }
                if !id.is_empty() {
                    out.push(id.clone());
                }
                return;
            }
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(child_el) => walk(child_el, out),
                ChildNode::Text {
                    id,
                    value: Expr::Str(_),
                    ..
                } if !id.is_empty() => {
                    out.push(id.clone());
                }
                _ => {}
            }
        }
    }

    let Ok(entry_doc) = graph.entry_doc() else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for comp in &entry_doc.components {
        if let Some(ref render) = comp.render {
            walk(render, &mut ids);
        }
    }
    ids
}

fn collect_node_labels(graph: &PcGraph) -> BTreeMap<String, String> {
    fn format_text_label(name: Option<&str>, value: &Expr) -> String {
        if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
            return n.to_string();
        }
        if let Expr::Str(raw) = value {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let snippet: String = trimmed.chars().take(24).collect();
                let suffix = if trimmed.chars().count() > 24 { "…" } else { "" };
                return format!("Text \"{snippet}{suffix}\"");
            }
        }
        "Text".to_string()
    }

    fn walk(el: &ElementNode, out: &mut BTreeMap<String, String>) {
        if !el.id.is_empty() {
            let label = if let Some(name) = el.name.as_deref().filter(|s| !s.trim().is_empty()) {
                name.to_string()
            } else if el.tag == "Text" && el.children.len() == 1 {
                if let ChildNode::Text { name, value, .. } = &el.children[0] {
                    format_text_label(name.as_deref(), value)
                } else {
                    el.tag.clone()
                }
            } else {
                el.tag.clone()
            };
            out.insert(el.id.clone(), label);
        }
        for ch in &el.children {
            match ch {
                ChildNode::Element(child_el) => walk(child_el, out),
                ChildNode::Text {
                    id, name, value, ..
                } if !id.is_empty() => {
                    out.insert(id.clone(), format_text_label(name.as_deref(), value));
                }
                _ => {}
            }
        }
    }

    let mut labels = BTreeMap::new();
    for doc in graph.documents.values() {
        for comp in &doc.components {
            if let Some(ref render) = comp.render {
                walk(render, &mut labels);
            }
        }
    }
    labels
}

fn extract_native_frames(graph: &PcGraph, previewable_components: &[String]) -> Vec<Value> {
    let Ok(entry_doc) = graph.entry_doc() else {
        return Vec::new();
    };
    let mut frames = Vec::new();
    for comp in &entry_doc.components {
        if !previewable_components.is_empty()
            && !previewable_components.iter().any(|name| name == &comp.name)
        {
            continue;
        }
        let bounds = comp
            .doc
            .as_ref()
            .and_then(DocComment::frame_bounds)
            .or_else(|| {
                comp.render
                    .as_ref()
                    .and_then(|r| r.doc.as_ref())
                    .and_then(DocComment::frame_bounds)
            });
        let Some((x, y, width, height)) = bounds else {
            continue;
        };
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let label = comp
            .doc
            .as_ref()
            .and_then(|d| d.string_annotation("label"))
            .unwrap_or_else(|| comp.name.clone());
        let root_id = comp.render.as_ref().map(|r| r.id.clone());
        frames.push(json!({
            "id": comp.id,
            "rootId": root_id,
            "component": comp.name,
            "label": label,
            "x": x,
            "y": y,
            "width": width,
            "height": height,
        }));
    }
    frames
}

use crate::compose::{compile_compose_with_options, ComposeOptions};
use crate::schema::{compose_schema, swiftui_schema};
use crate::swift::{compile_swiftui_with_options, SwiftUiOptions};
use crate::collect_platform_bindings;

pub fn swiftui_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "swiftui".to_string(),
        label: "SwiftUI Native".to_string(),
        category_label: Some("iOS / macOS".to_string()),
        plural_label: Some("SwiftUI Views".to_string()),
        surface_kind: EngineSurfaceKind::Dom,
        default_entry_file: Some("app.pc".to_string()),
        default_element_tag: Some("VStack".to_string()),
        clock_model: ClockModel::Static,
        modes: vec![
            EngineModeSpec {
                id: "design".to_string(),
                label: "Design".to_string(),
                pointer: "studio".to_string(),
                clock: "paused".to_string(),
            },
            EngineModeSpec {
                id: "preview".to_string(),
                label: "Preview".to_string(),
                pointer: "content".to_string(),
                clock: "paused".to_string(),
            },
        ],
        interaction: Some(EngineInteractionCapabilities {
            hit_test: true,
            drill_in: false,
            geometry_cadence: "on-layout".to_string(),
            measurements: vec![],
            drop_placements: vec![],
        }),
        composition: Some(EngineCompositionCapabilities {
            mountable: true,
            accepts_child_targets: Vec::new(),
            intrinsic_aspect: None,
        }),
        preview_policy: None,
        supports_node_rects: true,
        supports_computed_props: false,
        supports_variants: true,
        supports_timeline: false,
        supports_scenes: false,
        supports_drivers: false,
        supports_cues: false,
        supports_roll_sweep: false,
        supports_cutout: false,
        supports_multi_surface: false,
        supports_child_mounts: true,
        supports_bundle_export: false,
    }
}

fn element_to_rendered_node(
    graph: &PcGraph,
    file: &str,
    entry_target: &str,
    el: &ElementNode,
) -> RenderedNode {
    let label = el
        .name
        .as_deref()
        .map(|n| format!("{} ({n})", el.tag))
        .unwrap_or_else(|| el.tag.clone());
    let mount_target = graph
        .resolve_component(file, el.namespace.as_deref(), &el.tag)
        .and_then(|(target_file, _)| graph.documents.get(&target_file))
        .map(|doc| doc.effective_target())
        .filter(|t| *t != "any" && *t != entry_target)
        .map(str::to_string);
    let mut children = Vec::new();
    for ch in &el.children {
        match ch {
            ChildNode::Element(child_el) => {
                children.push(element_to_rendered_node(graph, file, entry_target, child_el));
            }
            ChildNode::Slot { children: slot_children, .. }
            | ChildNode::Insert { children: slot_children, .. } => {
                for sc in slot_children {
                    if let ChildNode::Element(child_el) = sc {
                        children.push(element_to_rendered_node(graph, file, entry_target, child_el));
                    }
                }
            }
            ChildNode::Text { id, name, .. } if !id.is_empty() => {
                children.push(RenderedNode {
                    id: id.clone(),
                    source_id: id.clone(),
                    instance_id: None,
                    label: name
                        .as_deref()
                        .map(|n| format!("Text ({n})"))
                        .unwrap_or_else(|| "Text".to_string()),
                    kind: "Text".to_string(),
                    mount_target: None,
                    children: Vec::new(),
                });
            }
            _ => {}
        }
    }
    RenderedNode {
        id: el.id.clone(),
        source_id: el.id.clone(),
        instance_id: None,
        label,
        kind: el.tag.clone(),
        mount_target,
        children,
    }
}

/// First-party [`PaperclipTargetEngine`] for `target swiftui`.
pub struct SwiftUiTargetEngine;

impl SwiftUiTargetEngine {
    /// Compile a `target swiftui` graph using an explicit [`TargetSchemaRegistry`] so
    /// `platform_bindings` (e.g. `custom/lottie` -> `DotworkLottieView`) are emitted in both
    /// `swift` and `instrumentedSwift`.
    pub fn compile_with_registry(
        &self,
        graph: &PcGraph,
        registry: &TargetSchemaRegistry,
    ) -> Result<EngineCompileOutput, String> {
        let ctx = EngineCompileContext {
            schema_registry: Some(registry),
            ..EngineCompileContext::default()
        };
        self.compile_with_context(graph, &ctx)
    }

    fn compile_inner(
        &self,
        graph: &PcGraph,
        platform_bindings: BTreeMap<String, paperclip::PlatformAdapterBinding>,
    ) -> Result<EngineCompileOutput, String> {
        let compiled = compile_swiftui_with_options(
            graph,
            &SwiftUiOptions {
                platform_bindings: platform_bindings.clone(),
                ..Default::default()
            },
        )?;
        let instrumented = compile_swiftui_with_options(
            graph,
            &SwiftUiOptions {
                instrument_bounds: true,
                emit_previews: false,
                platform_bindings,
                ..Default::default()
            },
        )?;
        let mut nodes = Vec::new();
        if let Ok(entry_doc) = graph.entry_doc() {
            for comp in &entry_doc.components {
                if let Some(ref render) = comp.render {
                    nodes.push(element_to_rendered_node(graph, &graph.entry, "swiftui", render));
                }
            }
        }
        let default_component = compiled
            .previewable_components
            .last()
            .cloned()
            .or_else(|| compiled.emitted_components.last().cloned());
        let frames = extract_native_frames(graph, &compiled.previewable_components);
        let text_node_ids = collect_literal_text_node_ids(graph);
        let node_labels = collect_node_labels(graph);
        Ok(EngineCompileOutput {
            target_id: "swiftui".to_string(),
            capabilities: swiftui_capabilities(),
            nodes,
            payload: json!({
                "swift": compiled.swift,
                "instrumentedSwift": instrumented.swift,
                "emittedComponents": compiled.emitted_components,
                "previewableComponents": compiled.previewable_components,
                "emittedTypes": compiled.emitted_types,
                "defaultComponent": default_component,
                "frames": frames,
                "textNodeIds": text_node_ids,
                "nodeLabels": node_labels,
            }),
            mounted_artifacts: BTreeMap::new(),
            typed_payload: Default::default(),
        })
    }
}

impl PaperclipTargetEngine for SwiftUiTargetEngine {
    fn target_id(&self) -> &str {
        "swiftui"
    }

    fn schema(&self) -> TargetSchema {
        swiftui_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        swiftui_capabilities()
    }

    fn style_model(&self) -> Option<Arc<dyn TargetStyleModel>> {
        Some(Arc::new(crate::style_model::SwiftUiStyleModel))
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        self.compile_inner(graph, BTreeMap::new())
    }

    fn compile_with_context(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        let bindings = ctx
            .schema_registry
            .map(|reg| collect_platform_bindings(reg, "swiftui"))
            .unwrap_or_default();
        self.compile_inner(graph, bindings)
    }
}

pub fn compose_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "compose".to_string(),
        label: "Jetpack Compose".to_string(),
        category_label: Some("Android / Kotlin".to_string()),
        plural_label: Some("Compose Screens".to_string()),
        surface_kind: EngineSurfaceKind::Dom,
        default_entry_file: Some("app.pc".to_string()),
        default_element_tag: Some("Column".to_string()),
        clock_model: ClockModel::Static,
        modes: vec![
            EngineModeSpec {
                id: "design".to_string(),
                label: "Design".to_string(),
                pointer: "studio".to_string(),
                clock: "paused".to_string(),
            },
            EngineModeSpec {
                id: "preview".to_string(),
                label: "Preview".to_string(),
                pointer: "content".to_string(),
                clock: "running".to_string(),
            },
        ],
        interaction: Some(EngineInteractionCapabilities {
            hit_test: true,
            drill_in: false,
            geometry_cadence: "on-layout".to_string(),
            measurements: vec![],
            drop_placements: vec![],
        }),
        composition: None,
        preview_policy: None,
        supports_node_rects: true,
        supports_computed_props: false,
        supports_variants: true,
        supports_timeline: false,
        supports_scenes: false,
        supports_drivers: false,
        supports_cues: false,
        supports_roll_sweep: false,
        supports_cutout: false,
        supports_multi_surface: false,
        supports_child_mounts: false,
        supports_bundle_export: false,
    }
}

/// First-party [`PaperclipTargetEngine`] for `target compose` (Android / Kotlin Jetpack Compose).
pub struct ComposeTargetEngine;

impl PaperclipTargetEngine for ComposeTargetEngine {
    fn target_id(&self) -> &str {
        "compose"
    }

    fn schema(&self) -> TargetSchema {
        compose_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        compose_capabilities()
    }

    fn style_model(&self) -> Option<Arc<dyn TargetStyleModel>> {
        Some(Arc::new(crate::style_model::ComposeStyleModel))
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        self.compile_with_context(graph, &EngineCompileContext::default())
    }

    fn compile_with_context(
        &self,
        graph: &PcGraph,
        ctx: &EngineCompileContext<'_>,
    ) -> Result<EngineCompileOutput, String> {
        let platform_bindings = ctx
            .schema_registry
            .map(|reg| collect_platform_bindings(reg, "compose"))
            .unwrap_or_default();
        let compiled = compile_compose_with_options(
            graph,
            &ComposeOptions {
                platform_bindings,
                ..Default::default()
            },
        )?;
        let mut nodes = Vec::new();
        if let Ok(entry_doc) = graph.entry_doc() {
            for comp in &entry_doc.components {
                if let Some(ref render) = comp.render {
                    nodes.push(element_to_rendered_node(graph, &graph.entry, "compose", render));
                }
            }
        }
        let default_component = compiled.emitted_components.last().cloned();
        let frames = extract_native_frames(graph, &compiled.emitted_components);
        let text_node_ids = collect_literal_text_node_ids(graph);
        let node_labels = collect_node_labels(graph);
        Ok(EngineCompileOutput {
            target_id: "compose".to_string(),
            capabilities: compose_capabilities(),
            nodes,
            payload: json!({
                "kotlin": compiled.kotlin,
                "emittedComponents": compiled.emitted_components,
                "previewableComponents": compiled.emitted_components,
                "emittedTypes": compiled.emitted_types,
                "defaultComponent": default_component,
                "frames": frames,
                "textNodeIds": text_node_ids,
                "nodeLabels": node_labels,
            }),
            mounted_artifacts: BTreeMap::new(),
            typed_payload: Default::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::MemoryFileLoader;

    #[test]
    fn compose_target_engine_compiles_kotlin_and_outline_nodes() {
        let src = r#"
target compose

public component AndroidPulseCard {
  prop title = "Daily Steps"
  render Column {
    style { padding: 16px; gap: 8px; background: #111827; borderRadius: 16px }
    Text { style { fontSize: 18px; fontWeight: 700; color: #f8fafc } text title }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("app.pc", src);
        let graph = PcGraph::load("app.pc", &loader).expect("parse compose pc");
        let engine = ComposeTargetEngine;
        let out = engine.compile(&graph).expect("compile compose target");
        assert_eq!(out.target_id, "compose");
        assert!(!out.nodes.is_empty());
        let kotlin = out.payload["kotlin"].as_str().unwrap_or("");
        assert!(kotlin.contains("@Composable"));
        assert!(kotlin.contains("fun AndroidPulseCard"));
        assert_eq!(out.payload["defaultComponent"].as_str(), Some("AndroidPulseCard"));
    }

    #[test]
    fn swiftui_target_engine_compiles_and_instruments_bounds() {
        let src = r#"
target swiftui

public component PulseCard {
  prop title = "Daily Rings"
  render VStack {
    style { padding: 16px; gap: 8px; background: #101827; borderRadius: 14px }
    HStack {
      Image(systemName: "flame.fill") { style { color: #fb923c } }
      Spacer
      Text { style { fontSize: 18px; fontWeight: 700; color: #f8fafc } text title }
    }
    ProgressView(value: 0.72, total: 1.0)
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("app.pc", src);
        let graph = PcGraph::load("app.pc", &loader).expect("parse swiftui pc");
        let engine = SwiftUiTargetEngine;
        let out = engine
            .compile(&graph)
            .expect("compile swiftui target");
        assert_eq!(out.target_id, "swiftui");
        assert!(!out.nodes.is_empty());
        let swift = out.payload["swift"].as_str().unwrap_or("");
        let inst = out.payload["instrumentedSwift"].as_str().unwrap_or("");
        assert!(swift.contains("Image(systemName: \"flame.fill\")"));
        assert!(swift.contains("Spacer()"));
        assert!(swift.contains("ProgressView(value: Double(0.72), total: Double(1))"));
        assert!(!swift.contains(".dwTrackRect("), "production swift must stay uninstrumented");
        assert!(!swift.contains(".dwTrackInstance("), "production swift must stay uninstrumented");
        assert!(inst.contains(".dwTrackRect("), "instrumented swift must include bounds tracking");
        assert_eq!(out.payload["defaultComponent"].as_str(), Some("PulseCard"));

        // Component call sites emit `.dwTrackInstance("<callSiteId>")` so repeated instances
        // get deterministic hierarchical `instanceId/leafId` provenance (zero positional `@0/@1` drift).
        let inst_src = r#"
target swiftui
public component Row {
  prop title = "Row"
  render HStack { Text { text title } }
}
public component Screen {
  render VStack {
    Row first(title: "Today")
    Row second(title: "Yesterday")
  }
}
"#;
        let inst_loader = MemoryFileLoader::default().with_file("screen.pc", inst_src);
        let inst_graph = PcGraph::load("screen.pc", &inst_loader).expect("parse screen.pc");
        let inst_out = engine.compile(&inst_graph).expect("compile screen.pc");
        let prod_swift = inst_out.payload["swift"].as_str().unwrap_or("");
        let dev_swift = inst_out.payload["instrumentedSwift"].as_str().unwrap_or("");
        assert!(!prod_swift.contains(".dwTrackInstance("));
        assert_eq!(
            dev_swift.matches(".dwTrackInstance(").count(),
            2,
            "each component call site must emit .dwTrackInstance(<id>): {dev_swift}"
        );
    }

    #[test]
    fn native_engines_extract_explicit_frame_annotations_for_multi_screen_canvas() {
        let swift_src = r#"
target swiftui

/** @frame(x: 0, y: 0, width: 393, height: 852) */
public component HomeScreen {
  render VStack {
    Text { text "Home" }
  }
}

/** @frame(x: 440, y: 0, width: 393, height: 852) */
public component SettingsScreen {
  render VStack {
    Text { text "Settings" }
  }
}

public component HelperRow {
  prop label: string
  render HStack {
    Text { text label }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("app.pc", swift_src);
        let graph = PcGraph::load("app.pc", &loader).expect("parse swiftui frames");
        let out = SwiftUiTargetEngine.compile(&graph).expect("compile swiftui frames");
        let frames = out.payload["frames"].as_array().expect("frames array");
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0]["component"].as_str(), Some("HomeScreen"));
        assert_eq!(frames[0]["x"].as_f64(), Some(0.0));
        assert_eq!(frames[0]["width"].as_f64(), Some(393.0));
        assert!(frames[0]["rootId"].as_str().is_some());
        assert_eq!(frames[1]["component"].as_str(), Some("SettingsScreen"));
        assert_eq!(frames[1]["x"].as_f64(), Some(440.0));

        let compose_src = r#"
target compose

/** @frame(x: 20, y: 40, width: 412, height: 915) */
public component FeedScreen {
  render Column {
    Text { text "Feed" }
  }
}
"#;
        let cloader = MemoryFileLoader::default().with_file("app.pc", compose_src);
        let cgraph = PcGraph::load("app.pc", &cloader).expect("parse compose frames");
        let cout = ComposeTargetEngine.compile(&cgraph).expect("compile compose frames");
        let cframes = cout.payload["frames"].as_array().expect("compose frames array");
        assert_eq!(cframes.len(), 1);
        assert_eq!(cframes[0]["component"].as_str(), Some("FeedScreen"));
        assert_eq!(cframes[0]["x"].as_f64(), Some(20.0));
        assert_eq!(cframes[0]["y"].as_f64(), Some(40.0));
        assert_eq!(cframes[0]["width"].as_f64(), Some(412.0));
        assert_eq!(cframes[0]["height"].as_f64(), Some(915.0));
    }

    #[test]
    fn swiftui_target_engine_mounts_brushwork_and_lottie_with_registry() {
        use paperclip::engine::EngineRegistry;

        let lottie_schema_json =
            include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
        let brushwork_schema_json = r#"{
            "id": "dotwork/brushwork",
            "label": "Brushwork",
            "description": "Portable GPU brushwork",
            "runtime": "portable-gpu",
            "mountable": true,
            "allowUnknownElements": true
        }"#;

        let mut reg = EngineRegistry::new();
        reg.register(Box::new(SwiftUiTargetEngine));
        reg.register_json_schema(lottie_schema_json)
            .expect("register lottie schema");
        reg.register_json_schema(brushwork_schema_json)
            .expect("register brushwork schema");

        let loader = MemoryFileLoader::default()
            .with_file(
                "lottie/breathing-dot.pc",
                r##"
target custom/lottie
public component BreathingDot {
  render Lottie comp(src: "procedural", width: 128, height: 128) {
    Ellipse core(x: 64, y: 64, width: 48, height: 48, fill: "#52ffd8", motion: "pulse")
  }
}
"##,
            )
            .with_file(
                "brushwork/alien-orb.pc",
                r##"
target dotwork/brushwork
public component AlienOrb {
  render Book b {}
}
"##,
            )
            .with_file(
                "app.pc",
                r##"
target swiftui
import "./lottie/breathing-dot.pc" as spinner
import "./brushwork/alien-orb.pc" as orb

public component HomeScreen {
  render VStack {
    spinner.BreathingDot loader(speed: 1.5, playing: true)
    orb.AlienOrb hero(accentRole: "#52ffd8")
  }
}
"##,
            );

        let graph = PcGraph::load("app.pc", &loader).expect("load swiftui app.pc");
        let diags = paperclip::validate_graph(&graph, &reg.schema_registry());
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == paperclip::DiagnosticSeverity::Error)
            .collect();
        assert!(errors.is_empty(), "expected 0 validation errors, got: {errors:#?}");

        let out = reg
            .compile_with_mounts(&graph, &EngineCompileContext::default())
            .expect("compile_with_mounts for swiftui");
        assert!(out.capabilities.supports_child_mounts);
        assert_eq!(out.mounted_artifacts.len(), 2, "expected both child mounts compiled");
        assert!(
            out.mounted_artifacts.values().any(|a| a.target_id == "custom/lottie"),
            "missing custom/lottie mounted artifact"
        );
        assert!(
            out.mounted_artifacts
                .values()
                .any(|a| a.target_id == "dotwork/brushwork"),
            "missing dotwork/brushwork mounted artifact"
        );

        // Verify RenderedNode tree carries mount_target on both mounted children
        fn collect_mount_targets(nodes: &[RenderedNode], out: &mut Vec<String>) {
            for n in nodes {
                if let Some(ref mt) = n.mount_target {
                    out.push(mt.clone());
                }
                collect_mount_targets(&n.children, out);
            }
        }
        let mut mount_targets = Vec::new();
        collect_mount_targets(&out.nodes, &mut mount_targets);
        assert!(mount_targets.contains(&"custom/lottie".to_string()), "{mount_targets:?}");
        assert!(
            mount_targets.contains(&"dotwork/brushwork".to_string()),
            "{mount_targets:?}"
        );

        // Verify both `swift` and `instrumentedSwift` emit platform-adapter DotworkLottieView
        // (with asset stem `name: "breathing-dot"` and Swift init arg order `playing` before `speed`)
        // AND pure-Metal `DotworkView("alien-orb")`, with deduplicated `DotworkPlayer` import.
        for key in ["swift", "instrumentedSwift"] {
            let src = out.payload[key].as_str().unwrap_or("");
            assert!(
                src.contains("DotworkLottieView(name: \"breathing-dot\", playing: true, speed: 1.5)"),
                "{key} missing properly ordered DotworkLottieView:\n{src}"
            );
            assert!(
                src.contains("DotworkView(\"alien-orb\")"),
                "{key} missing DotworkView(\"alien-orb\"):\n{src}"
            );
            assert_eq!(
                src.matches("import DotworkPlayer").count(),
                1,
                "{key} must deduplicate DotworkPlayer import:\n{src}"
            );
        }
    }
}
