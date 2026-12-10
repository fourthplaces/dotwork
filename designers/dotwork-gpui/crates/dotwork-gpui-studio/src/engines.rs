//! Side-effecting `@fourthplaces/machine` Engines for Dotwork GPUI Studio.
//!
//! Engines react to state transitions and emit follow-up past-tense facts without mutating
//! `DotworkState` directly — keeping reducers pure and UI views completely dumb.

use std::collections::BTreeMap;

use dotwork_studio_machine::{
    CanvasEvent, DesignerEvent, DotworkEvent, DotworkState, Engine, EngineKind, LookModel,
    NativeBoundsRect, WorkspaceEvent,
};
use serde_json::json;

use crate::stage::CURRENTS_BUNDLE_JSON;

/// Boots starter projects from Gallery cards and handles local Assist staging when offline.
pub struct StudioOrchestratorEngine;

impl Engine for StudioOrchestratorEngine {
    fn name(&self) -> &'static str {
        "studio_orchestrator"
    }

    fn on_event(
        &mut self,
        _prev: &DotworkState,
        next: &DotworkState,
        event: &DotworkEvent,
        outbox: &mut Vec<DotworkEvent>,
    ) {
        match event {
            DotworkEvent::Workspace(WorkspaceEvent::GalleryProjectOpened {
                title, engine, ..
            }) => {
                // If opening a project from Gallery and no boards exist yet (or switching projects),
                // spawn an artboard tailored to that engine.
                let (w, h) = match engine {
                    EngineKind::SwiftUi => (393.0, 680.0),
                    EngineKind::HtmlWeb => (760.0, 500.0),
                    EngineKind::GpuSkin | EngineKind::Brushwork => (720.0, 480.0),
                };
                outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardAdded {
                    title: title.clone(),
                    engine: *engine,
                    width: w,
                    height: h,
                }));
            }
            DotworkEvent::Canvas(CanvasEvent::BoardAdded { engine, .. }) => {
                let Some(board_id) = next.selection.selected_board else {
                    return;
                };
                match engine {
                    EngineKind::GpuSkin => {
                        if let Ok(look) = LookModel::from_bundle_json(CURRENTS_BUNDLE_JSON) {
                            outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardLookLoaded {
                                board_id,
                                bundle_json: CURRENTS_BUNDLE_JSON.to_string(),
                                look,
                            }));
                        }
                    }
                    EngineKind::Brushwork => {
                        let look = synthetic_brushwork_look();
                        outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardLookLoaded {
                            board_id,
                            bundle_json: String::new(),
                            look,
                        }));
                    }
                    EngineKind::SwiftUi => {
                        let look = synthetic_swiftui_look();
                        outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardLookLoaded {
                            board_id,
                            bundle_json: String::new(),
                            look,
                        }));
                        outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardNativeRectsUpdated {
                            board_id,
                            rects: vec![
                                NativeBoundsRect {
                                    node_id: "HeroCard".into(),
                                    x: 24.0,
                                    y: 36.0,
                                    width: 345.0,
                                    height: 180.0,
                                },
                                NativeBoundsRect {
                                    node_id: "MetricRow".into(),
                                    x: 24.0,
                                    y: 236.0,
                                    width: 345.0,
                                    height: 92.0,
                                },
                                NativeBoundsRect {
                                    node_id: "PrimaryCTA".into(),
                                    x: 24.0,
                                    y: 356.0,
                                    width: 345.0,
                                    height: 52.0,
                                },
                            ],
                        }));
                    }
                    EngineKind::HtmlWeb => {
                        let look = synthetic_html_look();
                        outbox.push(DotworkEvent::Canvas(CanvasEvent::BoardLookLoaded {
                            board_id,
                            bundle_json: String::new(),
                            look,
                        }));
                    }
                }
            }
            DotworkEvent::Designer(DesignerEvent::PromptSubmitted { board_id, prompt }) => {
                let lower = prompt.to_ascii_lowercase();
                let mut overrides = BTreeMap::new();
                let label = if lower.contains("calm") || lower.contains("slow") {
                    overrides.insert("speed".into(), json!(0.35));
                    "Calm Drift"
                } else if lower.contains("warm") || lower.contains("amber") || lower.contains("gold")
                {
                    overrides.insert("tint".into(), json!("#f59e0b"));
                    overrides.insert("speed".into(), json!(1.15));
                    "Amber Glow"
                } else if lower.contains("vivid") || lower.contains("fast") || lower.contains("energy")
                {
                    overrides.insert("speed".into(), json!(2.2));
                    overrides.insert("scale".into(), json!(1.8));
                    "High Energy"
                } else {
                    overrides.insert("speed".into(), json!(1.4));
                    "Studio Variation"
                };

                // Map onto actual dial IDs on this board if present.
                let mut mapped = BTreeMap::new();
                if let Some(board) = next.canvas.boards.iter().find(|b| b.id == *board_id) {
                    if let Some(look) = &board.look {
                        for d in look.visible_dials() {
                            if let Some(v) = overrides.get(&d.id) {
                                mapped.insert(d.id.clone(), v.clone());
                            } else if mapped.len() < 2 {
                                match &d.kind {
                                    dotwork_studio_machine::DialKind::Number { min, max, .. } => {
                                        let mid = min + (max - min) * 0.68;
                                        mapped.insert(d.id.clone(), json!(d.snap_and_clamp(mid)));
                                    }
                                    dotwork_studio_machine::DialKind::Color => {
                                        if lower.contains("warm") || lower.contains("amber") {
                                            mapped.insert(d.id.clone(), json!("#f59e0b"));
                                        } else {
                                            mapped.insert(d.id.clone(), json!("#38bdf8"));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                if mapped.is_empty() {
                    mapped = overrides;
                }

                let reply = if next.session.connected {
                    format!("Staged \"{label}\" for \"{prompt}\" (synced via dotwork-server).")
                } else {
                    format!(
                        "Staged local variation \"{label}\" for \"{prompt}\". Connect dotwork-server for live LLM synthesis."
                    )
                };

                outbox.push(DotworkEvent::Designer(DesignerEvent::ResponseReceived {
                    board_id: *board_id,
                    reply,
                    staged_label: Some(label.to_string()),
                    staged_overrides: Some(mapped),
                }));
            }
            _ => {}
        }
    }
}

fn synthetic_swiftui_look() -> LookModel {
    let json = serde_json::json!({
        "id": "prism-swiftui",
        "title": "Prism Phone (SwiftUI)",
        "scenes": [
            { "id": "dark", "label": "Midnight Glass", "params": { "cornerRadius": 24, "accent": "#818cf8", "elevation": 0.6 } },
            { "id": "editorial", "label": "Paper Light", "params": { "cornerRadius": 16, "accent": "#0ea5e9", "elevation": 0.25 } },
            { "id": "arcade", "label": "Neon Arcade", "params": { "cornerRadius": 28, "accent": "#f43f5e", "elevation": 0.9 } }
        ],
        "params": [
            { "id": "cornerRadius", "label": "Corner Radius", "group": "Surface", "type": "number", "min": 0, "max": 40, "step": 1, "unit": "pt", "default": 24 },
            { "id": "elevation", "label": "Glass Depth", "group": "Surface", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.6 },
            { "id": "accent", "label": "Tint", "group": "Color", "type": "color", "default": "#818cf8" }
        ],
        "stateLayers": [
            { "id": "colorScheme", "label": "Appearance", "states": ["dark", "light"] }
        ],
        "cues": ["hapticTap", "sheetPresent"]
    });
    LookModel::from_bundle_json(&json.to_string()).expect("synthetic swiftui look")
}

fn synthetic_html_look() -> LookModel {
    let json = serde_json::json!({
        "id": "studio-html-kit",
        "title": "Studio Design Kit (HTML)",
        "scenes": [
            { "id": "geist", "label": "Monochrome Geist", "params": { "gap": 12, "radius": 8, "accent": "#6ee7b7" } },
            { "id": "compact", "label": "Compact Density", "params": { "gap": 6, "radius": 5, "accent": "#6095ff" } }
        ],
        "params": [
            { "id": "gap", "label": "Grid Gap", "group": "Layout", "type": "number", "min": 2, "max": 32, "step": 2, "unit": "px", "default": 12 },
            { "id": "radius", "label": "Corner Radius", "group": "Layout", "type": "number", "min": 0, "max": 24, "step": 1, "unit": "px", "default": 8 },
            { "id": "accent", "label": "Accent", "group": "Theme", "type": "color", "default": "#6ee7b7" }
        ],
        "cues": ["pulseHover"]
    });
    LookModel::from_bundle_json(&json.to_string()).expect("synthetic html look")
}

fn synthetic_brushwork_look() -> LookModel {
    let json = serde_json::json!({
        "id": "brushwork-impasto",
        "title": "Brushwork Impasto",
        "scenes": [
            { "id": "dawn", "label": "Harbor Dawn", "params": { "impasto": 0.72, "viscosity": 0.55, "pigment": "#fbbf24", "seed": 42 } },
            { "id": "cobalt", "label": "Cobalt Swirl", "params": { "impasto": 0.9, "viscosity": 0.35, "pigment": "#38bdf8", "seed": 108 } }
        ],
        "params": [
            { "id": "impasto", "label": "Impasto Relief", "group": "Brush", "type": "number", "min": 0, "max": 1, "step": 0.02, "default": 0.72 },
            { "id": "viscosity", "label": "Viscosity", "group": "Brush", "type": "number", "min": 0.1, "max": 1, "step": 0.05, "default": 0.55 },
            { "id": "pigment", "label": "Pigment", "group": "Color", "type": "color", "default": "#fbbf24" },
            { "id": "seed", "label": "Stroke Seed", "group": "Brush", "type": "seed", "default": 42 }
        ],
        "cues": ["windGust"]
    });
    LookModel::from_bundle_json(&json.to_string()).expect("synthetic brushwork look")
}
