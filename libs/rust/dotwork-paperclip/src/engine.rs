//! [`PaperclipTargetEngine`] implementations for Dotwork's two first-party rendering engines:
//! `dotwork/skin` (GPU WGSL shader skins) and `dotwork/brushwork` (painterly particle books).

use std::collections::BTreeMap;

use paperclip::{PcGraph, TargetSchema};
use paperclip::engine::{
    default_mount_interface, ClockModel, ComponentPreviewPolicy, EngineCapabilities,
    EngineCompileOutput, EngineCompositionCapabilities, EngineInteractionCapabilities,
    EngineModeSpec, EngineRegistry, EngineSurfaceKind, MountInterface, MountParamSpec, MountSizing,
    PaperclipTargetEngine, RenderedNode,
};
use paperclip_html::{HtmlTargetEngine, MountCodegen};

use crate::book::lower_book_with_source_map;
use crate::schema::{brushwork_target_schema, skin_target_schema};
use crate::skin::lower_skin;

pub fn skin_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "dotwork/skin".to_string(),
        label: "Dotwork GPU Skin".to_string(),
        category_label: Some("Skin".to_string()),
        plural_label: Some("Skins".to_string()),
        surface_kind: EngineSurfaceKind::Canvas,
        default_entry_file: Some("skin.pc".to_string()),
        default_element_tag: Some("Layer".to_string()),
        clock_model: ClockModel::Scrubbable,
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
            drill_in: true,
            geometry_cadence: "static".to_string(),
            measurements: vec![],
            drop_placements: vec!["port".to_string()],
        }),
        composition: Some(EngineCompositionCapabilities {
            mountable: true,
            accepts_child_targets: vec!["dotwork/skin".to_string()],
            intrinsic_aspect: Some(16.0 / 9.0),
        }),
        preview_policy: Some(ComponentPreviewPolicy {
            poster: "atTime".to_string(),
            poster_time: Some(1.5),
            settle_steps: None,
            cost: "gpu".to_string(),
        }),
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_timeline: true,
        supports_scenes: false,
        supports_drivers: true,
        supports_cues: true,
        supports_roll_sweep: true,
        supports_cutout: true,
        supports_multi_surface: true,
        supports_child_mounts: false,
        supports_bundle_export: true,
    }
}

pub fn brushwork_capabilities() -> EngineCapabilities {
    EngineCapabilities {
        target_id: "dotwork/brushwork".to_string(),
        label: "Dotwork Brushwork".to_string(),
        category_label: Some("Brushwork".to_string()),
        plural_label: Some("Brushwork".to_string()),
        surface_kind: EngineSurfaceKind::Canvas,
        default_entry_file: Some("brushwork.pc".to_string()),
        default_element_tag: Some("Entity".to_string()),
        clock_model: ClockModel::Simulation,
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
            drill_in: true,
            geometry_cadence: "per-frame".to_string(),
            measurements: vec!["distance".to_string(), "attachment".to_string()],
            drop_placements: vec!["spatial".to_string(), "attach".to_string()],
        }),
        composition: Some(EngineCompositionCapabilities {
            mountable: true,
            accepts_child_targets: vec!["dotwork/brushwork".to_string()],
            intrinsic_aspect: Some(16.0 / 9.0),
        }),
        preview_policy: Some(ComponentPreviewPolicy {
            poster: "settled".to_string(),
            poster_time: None,
            settle_steps: Some(24),
            cost: "gpu".to_string(),
        }),
        supports_node_rects: true,
        supports_computed_props: true,
        supports_variants: true,
        supports_timeline: true,
        supports_scenes: true,
        supports_drivers: true,
        supports_cues: true,
        supports_roll_sweep: false,
        supports_cutout: true,
        supports_multi_surface: false,
        supports_child_mounts: false,
        supports_bundle_export: true,
    }
}

#[derive(Debug, Default)]
pub struct SkinTargetEngine;

impl PaperclipTargetEngine for SkinTargetEngine {
    fn target_id(&self) -> &str {
        "dotwork/skin"
    }

    fn schema(&self) -> TargetSchema {
        skin_target_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        skin_capabilities()
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let skin = lower_skin(graph, None)?;
        // Resolve real `.pc` AST `ElementNode.id`s for the root `Skin` and child `Pass` nodes
        // so clicking any node in Studio resolves directly in `pc/eval` and `pc/mutate`.
        let doc = graph.entry_doc().ok();
        let skin_comp = doc.and_then(|d| {
            d.components
                .iter()
                .find(|c| c.is_public)
                .or_else(|| d.components.first())
        });
        let root_source_id = skin_comp
            .and_then(|c| c.render.as_ref())
            .map(|r| r.id.clone());

        let mut nodes = Vec::new();
        if let Some(ref rid) = root_source_id {
            let mut pass_children = Vec::new();
            if let Some(render) = skin_comp.and_then(|c| c.render.as_ref()) {
                for ch in &render.children {
                    if let paperclip::ChildNode::Element(el) = ch {
                        if el.tag == "Pass" {
                            let pass_id = el
                                .args
                                .iter()
                                .find(|(k, _)| k == "id")
                                .and_then(|(_, v)| v.as_str_like())
                                .or(el.name.as_deref())
                                .unwrap_or(el.id.as_str())
                                .to_string();
                            pass_children.push(RenderedNode {
                                id: format!("pass:{pass_id}"),
                                source_id: el.id.clone(),
                                instance_id: None,
                                label: pass_id,
                                kind: "skin:pass".to_string(),
                                mount_target: None,
                                children: Vec::new(),
                            });
                        }
                    }
                }
            }
            nodes.push(RenderedNode {
                id: format!("skin:{}", skin.id),
                source_id: rid.clone(),
                instance_id: None,
                label: skin.name.clone(),
                kind: "skin:root".to_string(),
                mount_target: None,
                children: pass_children,
            });
        }
        for layer in &skin.layers {
            nodes.push(RenderedNode {
                id: format!("layer:{}", layer.id),
                source_id: root_source_id
                    .clone()
                    .unwrap_or_else(|| layer.id.clone()),
                instance_id: None,
                label: layer.label.clone().unwrap_or_else(|| layer.id.clone()),
                kind: "skin:layer".to_string(),
                mount_target: None,
                children: Vec::new(),
            });
        }
        let payload = serde_json::to_value(&skin)
            .map_err(|e| format!("serialize dotwork/skin payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "dotwork/skin".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
            mounted_artifacts: BTreeMap::new(),
            typed_payload: Default::default(),
        })
    }

    fn mount_interface(
        &self,
        graph: &PcGraph,
        component: &str,
    ) -> Result<MountInterface, String> {
        let mut iface = default_mount_interface(graph, component)?;
        // Skin runtime params are keyed by explicit `bind:` or leaf prop name (`flow.lines` -> `lines`).
        for p in &mut iface.params {
            if p.bind.is_none() {
                if let Some(leaf) = p.name.rsplit('.').next() {
                    if leaf != p.name {
                        p.bind = Some(leaf.to_string());
                    }
                }
            }
        }
        iface.sizing = Some(MountSizing::Responsive {
            min_width: None,
            min_height: None,
        });
        if let Ok(skin) = lower_skin(graph, None) {
            iface.scenes = skin.scenes.into_iter().map(|s| s.id).collect();
        }
        Ok(iface)
    }
}

#[derive(Debug, Default)]
pub struct BrushworkTargetEngine;

impl PaperclipTargetEngine for BrushworkTargetEngine {
    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn schema(&self) -> TargetSchema {
        brushwork_target_schema()
    }

    fn capabilities(&self) -> EngineCapabilities {
        brushwork_capabilities()
    }

    fn compile(&self, graph: &PcGraph) -> Result<EngineCompileOutput, String> {
        let lowered = lower_book_with_source_map(graph, None, &serde_json::Map::new())?;
        let mut nodes = Vec::new();
        // Emit per-scene containers carrying real `Scene` AST `source_id`s (so drilled-in canvas
        // tools know the exact parent `Scene` for live `insertChildElement` ops!), with per-hold
        // children carrying both component & call-site AST provenance recursively for nested rigs.
        fn build_hold_nodes(
            holds: &[(String, dotwork_brushwork::book::BookHold)],
            scene_idx: usize,
            lowered: &crate::book::LoweredBook,
        ) -> Vec<RenderedNode> {
            let mut out = Vec::with_capacity(holds.len());
            for (hold_id, hold) in holds {
                let ent_key = hold
                    .unknown
                    .get("of")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(hold_id.as_str());
                let inst_source_id = lowered
                    .hold_source_ids
                    .get(&(scene_idx, hold_id.clone()))
                    .cloned();
                let ent_source_id = lowered
                    .entity_source_ids
                    .get(ent_key)
                    .cloned()
                    .or_else(|| inst_source_id.clone())
                    .unwrap_or_else(|| hold_id.clone());
                let children = hold
                    .children
                    .as_ref()
                    .map(|ch| build_hold_nodes(&ch.0, scene_idx, lowered))
                    .unwrap_or_default();
                out.push(RenderedNode {
                    id: format!("scene:{scene_idx}:hold:{hold_id}"),
                    source_id: inst_source_id.clone().unwrap_or(ent_source_id),
                    instance_id: inst_source_id,
                    label: hold_id.clone(),
                    kind: "brushwork:hold".to_string(),
                    mount_target: None,
                    children,
                });
            }
            out
        }
        for (scene_idx, scene) in lowered.book.scenes.iter().enumerate() {
            let hold_children = scene
                .holds
                .as_ref()
                .map(|holds| build_hold_nodes(&holds.0, scene_idx, &lowered))
                .unwrap_or_default();
            let scene_source_id = lowered
                .scene_source_ids
                .get(scene_idx)
                .cloned()
                .unwrap_or_else(|| lowered.book_source_id.clone());
            let scene_label = scene
                .name
                .clone()
                .unwrap_or_else(|| format!("Scene {}", scene_idx + 1));
            nodes.push(RenderedNode {
                id: format!("scene:{scene_idx}"),
                source_id: scene_source_id,
                instance_id: None,
                label: scene_label,
                kind: "brushwork:scene".to_string(),
                mount_target: None,
                children: hold_children,
            });
        }
        if nodes.is_empty() {
            for id in lowered.book.entities.keys() {
                let source_id = lowered
                    .entity_source_ids
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| id.to_string());
                nodes.push(RenderedNode {
                    id: format!("entity:{id}"),
                    source_id,
                    instance_id: None,
                    label: id.to_string(),
                    kind: "brushwork:entity".to_string(),
                    mount_target: None,
                    children: Vec::new(),
                });
            }
        }
        let payload = serde_json::to_value(&lowered.book)
            .map_err(|e| format!("serialize dotwork/brushwork payload: {e}"))?;
        Ok(EngineCompileOutput {
            target_id: "dotwork/brushwork".to_string(),
            capabilities: self.capabilities(),
            nodes,
            payload,
            mounted_artifacts: BTreeMap::new(),
            typed_payload: Default::default(),
        })
    }

    fn mount_interface(
        &self,
        graph: &PcGraph,
        component: &str,
    ) -> Result<MountInterface, String> {
        let mut iface = default_mount_interface(graph, component)?;
        iface.sizing = Some(MountSizing::Responsive {
            min_width: None,
            min_height: None,
        });
        if let Ok(lowered) = lower_book_with_source_map(graph, None, &serde_json::Map::new()) {
            iface.scenes = lowered
                .book
                .scenes
                .iter()
                .enumerate()
                .map(|(i, s)| s.name.clone().unwrap_or_else(|| format!("scene-{i}")))
                .collect();
        }
        Ok(iface)
    }
}

/// Dotwork React/HTML mount codegen mapping cross-target mounts to `<DotworkCanvas />`
/// (`@dotwork/player/react`) and `<dotwork-canvas>` Web Components.
pub fn dotwork_mount_codegen() -> MountCodegen {
    MountCodegen {
        react_import: "@dotwork/player/react".to_string(),
        react_component: "DotworkCanvas".to_string(),
        html_tag: "dotwork-canvas".to_string(),
        bundle_extension: Some(".dotwork".to_string()),
        esm_module_import: None,
        role_constraint_key: Some("role".to_string()),
        per_target: BTreeMap::new(),
        mount_interfaces: BTreeMap::new(),
    }
}

fn compute_relative_engine_module_import(entry_file: &str, target_scene_file: &str) -> String {
    let scene_parent = std::path::Path::new(target_scene_file)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let engine_target = if scene_parent.is_empty() || scene_parent == "." {
        "engine".to_string()
    } else {
        format!("{scene_parent}/engine")
    };
    paperclip::compute_relative_import(entry_file, &engine_target)
}

/// Build a Dotwork [`MountCodegen`] populated with every child engine's [`MountInterface`]
/// referenced by `graph` — supporting both built-in engines (`dotwork/skin`, `dotwork/brushwork`)
/// and ANY custom engine plugin registered in `schemas` (`engines/*/schema.json`).
pub fn dotwork_mount_codegen_for_graph(graph: &PcGraph) -> MountCodegen {
    let schemas = crate::dotwork_schema_registry();
    dotwork_mount_codegen_for_graph_with_schemas(graph, &schemas)
}

pub fn dotwork_mount_codegen_for_graph_with_schemas(
    graph: &PcGraph,
    schemas: &paperclip::TargetSchemaRegistry,
) -> MountCodegen {
    let mut mc = dotwork_mount_codegen();
    let reg = dotwork_engine_registry();
    for (file, doc) in &graph.documents {
        let target = doc.effective_target();
        if matches!(target, "html" | "any" | "swiftui" | "compose") {
            continue;
        }
        // Direct ESM `<DotworkSurface engine={...}>` codegen for `web-dom` and web-backed
        // `platform-adapter` custom engines so Vite/Next/Webpack bundle and HMR
        // `engines/<name>/engine.ts` with zero export drift!
        if let Some(schema) = schemas.get(target) {
            let uses_web_surface = schema.runtime == paperclip::TargetRuntimeKind::WebDom
                || (schema.runtime == paperclip::TargetRuntimeKind::PlatformAdapter
                    && schema
                        .platform_bindings
                        .get("web")
                        .and_then(|b| b.engine.as_deref())
                        .is_some());
            if uses_web_surface && !mc.per_target.contains_key(target) {
                let esm_path = compute_relative_engine_module_import(&graph.entry, file);
                mc.per_target.insert(
                    target.to_string(),
                    MountCodegen {
                        react_import: "@dotwork/player/react".to_string(),
                        react_component: "DotworkSurface".to_string(),
                        html_tag: "dotwork-surface".to_string(),
                        bundle_extension: None,
                        esm_module_import: Some(esm_path),
                        role_constraint_key: None,
                        per_target: BTreeMap::new(),
                        mount_interfaces: BTreeMap::new(),
                    },
                );
            }
        }
        let sub_graph = PcGraph {
            entry: file.clone(),
            documents: graph.documents.clone(),
            resolved_imports: graph.resolved_imports.clone(),
            resolved_import_targets: graph.resolved_import_targets.clone(),
            file_packages: graph.file_packages.clone(),
            file_module_ids: graph.file_module_ids.clone(),
        };
        for comp in &doc.components {
            if !comp.is_public {
                continue;
            }
            if let Ok(iface) = reg.mount_interface(&sub_graph, &comp.name) {
                mc.mount_interfaces
                    .insert(format!("{file}::{}", comp.name), iface);
            } else if schemas.get(target).is_some() {
                // Schema-driven MountInterface for custom engines (`custom/*` portable-gpu / web-dom / platform-adapter)
                let params = comp
                    .all_props()
                    .into_iter()
                    .map(|(_, p)| MountParamSpec {
                        name: p.name.clone(),
                        bind: Some(p.name.clone()),
                        param_type: p
                            .type_expr
                            .as_ref()
                            .map(|t| format!("{t:?}").to_ascii_lowercase())
                            .unwrap_or_else(|| "any".to_string()),
                        default: p.default.as_ref().map(paperclip::expr_to_json_value),
                        constraints: BTreeMap::new(),
                    })
                    .collect();
                mc.mount_interfaces.insert(
                    format!("{file}::{}", comp.name),
                    MountInterface {
                        target_id: target.to_string(),
                        component_name: comp.name.clone(),
                        sizing: None,
                        params,
                        variants: Vec::new(),
                        scenes: Vec::new(),
                    },
                );
            }
        }
    }
    mc
}

/// Build an [`EngineRegistry`] populated with `html`, `dotwork/skin`, `dotwork/brushwork`,
/// `swiftui`, and `compose`.
pub fn dotwork_engine_registry() -> EngineRegistry {
    let mut reg = EngineRegistry::new();
    reg.register(Box::new(HtmlTargetEngine));
    reg.register(Box::new(SkinTargetEngine));
    reg.register(Box::new(BrushworkTargetEngine));
    reg.register(Box::new(paperclip_native::SwiftUiTargetEngine));
    reg.register(Box::new(paperclip_native::ComposeTargetEngine));
    reg
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::{MemoryFileLoader, PcGraph, TargetSchema};
    use paperclip_html::{emit_react_tsx_with, lower_html_css, HtmlNode};

    #[test]
    fn mixed_media_wrapper_lowers_children_and_emits_dotwork_surface_esm_import() {
        let schema_json = r##"{
            "id": "custom/liquid-glass",
            "label": "Liquid Glass",
            "description": "WebGL2 refraction wrapper",
            "runtime": "web-dom",
            "surface": "webgl2",
            "bleed": 12,
            "mountable": true,
            "embedModes": ["wrapper", "layer"],
            "acceptsChildrenFrom": ["html"],
            "elements": [
                {
                    "tag": "Surface",
                    "args": [
                        { "name": "viscosity", "type": "number", "default": 0.45 },
                        { "name": "accent", "type": "color", "default": "#52ffd8" }
                    ]
                }
            ]
        }"##;
        let schema: TargetSchema = serde_json::from_str(schema_json).expect("parse wrapper schema");
        assert!(schema.embed_modes.contains(&paperclip::EmbedMode::Wrapper));
        assert_eq!(schema.surface.as_deref(), Some("webgl2"));
        assert_eq!(schema.bleed, Some(12));
        assert_eq!(schema.accepts_children_from, vec!["html".to_string()]);

        let mut schemas = crate::dotwork_schema_registry();
        schemas.register(schema);

        let loader = MemoryFileLoader::default()
            .with_file(
                "pc/tokens.pc",
                r#"
public token accent = #52ffd8
public token ink = #f4f6fb
"#,
            )
            .with_file(
                "engines/liquid-glass/scene.pc",
                r#"
target custom/liquid-glass
public component LiquidSurface {
  prop viscosity: number = 0.45
  prop accent: color = #52ffd8
  render Surface(viscosity: viscosity, accent: accent)
}
"#,
            )
            .with_file(
                "pc/LiquidButton.pc",
                r#"
target html
import "./tokens.pc" as t
import "../engines/liquid-glass/scene.pc" as fx

public component LiquidButton {
  prop label: string = "Launch"
  prop viscosity: number = 0.55

  render fx.LiquidSurface shell(viscosity: viscosity, accent: t.accent) {
    button trigger(type: "button") {
      style {
        color: t.ink
        padding: 12px 24px
      }
      slot children { text label }
    }
  }
}
"#,
            );

        let graph = PcGraph::load("pc/LiquidButton.pc", &loader).expect("load wrapper graph");
        let diags = paperclip::validate_graph(&graph, &schemas);
        assert!(
            diags.is_empty(),
            "wrapper component with forwarded typed props and wrapped HTML children should validate cleanly with 0 diagnostics, got: {diags:?}"
        );
        let lowered = lower_html_css(&graph).expect("lower html css");
        assert_eq!(lowered.components.len(), 1);
        match &lowered.components[0].root {
            HtmlNode::MountedTarget {
                target, children, ..
            } => {
                assert_eq!(target, "custom/liquid-glass");
                assert_eq!(children.len(), 1, "wrapped <button> child must be preserved");
            }
            other => panic!("expected MountedTarget root, got {other:?}"),
        }

        let mount = dotwork_mount_codegen_for_graph_with_schemas(&graph, &schemas);
        let tsx = emit_react_tsx_with(&lowered, "./LiquidButton.pc.css", &mount);
        assert!(
            tsx.contains("import { DotworkSurface } from \"@dotwork/player/react\";"),
            "missing DotworkSurface import:\n{tsx}"
        );
        assert!(
            tsx.contains("from \"../engines/liquid-glass/engine\";"),
            "missing direct ESM engine import:\n{tsx}"
        );
        assert!(
            tsx.contains("<DotworkSurface ") && tsx.contains("</DotworkSurface>"),
            "expected wrapping <DotworkSurface>...</DotworkSurface>:\n{tsx}"
        );
        assert!(
            tsx.contains("className={rootClasses}")
                && tsx.contains("ref={ref as React.Ref<HTMLDivElement>}")
                && tsx.contains("style={props.style}")
                && tsx.contains("onSurfaceEvent={props.onSurfaceEvent}"),
            "expected root DotworkSurface to forward rootClasses, ref, style, and onSurfaceEvent:\n{tsx}"
        );
        assert!(
            tsx.contains("tokens={{ \"accent\": \"var(--accent)\" }}"),
            "expected live CSS token binding:\n{tsx}"
        );
        assert!(
            tsx.contains("type=\"button\"") && tsx.contains("props.children"),
            "expected wrapped semantic button + slot children:\n{tsx}"
        );
    }
}
