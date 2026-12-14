//! Dotwork-specific Paperclip [`TargetSchema`] definitions (`dotwork/skin` and
//! `dotwork/brushwork`) registered onto [`paperclip::TargetSchemaRegistry`].

use paperclip::{
    ElementRole, ElementSchema, EmbedMode, LinterRegistry, MotionSchema, PointerMode,
    ReactiveThemeBinding, RendererFallbackTier, TargetRuntimeKind, TargetSchema,
    TargetSchemaRegistry, TriggerSchema,
};
use paperclip_html::{html_target_schema, HtmlLinter};
use paperclip_native::{compose_schema, swiftui_schema, ComposeLinter, SwiftUiLinter};

/// Build a [`TargetSchemaRegistry`] preloaded with `html` (`paperclip-html`),
/// `swiftui` and `compose` (`paperclip-native`), plus Dotwork's `dotwork/skin` and
/// `dotwork/brushwork` targets.
pub fn dotwork_schema_registry() -> TargetSchemaRegistry {
    let mut reg = TargetSchemaRegistry::new();
    reg.register(html_target_schema());
    reg.register(swiftui_schema());
    reg.register(compose_schema());
    reg.register(skin_target_schema());
    reg.register(brushwork_target_schema());
    reg
}

/// Build a [`TargetSchemaRegistry`] preloaded with first-party targets PLUS any custom engine
/// `engines/*/schema.json` discovered at or above `root` (up to 4 ancestors).
/// When `allowed_roots` is non-empty, ancestor traversal stops immediately before crossing
/// outside any canonicalized allowed root so sandboxed servers never read parent directories.
pub fn dotwork_schema_registry_for_dir_bounded(
    root: &std::path::Path,
    allowed_roots: &[std::path::PathBuf],
) -> TargetSchemaRegistry {
    let mut reg = dotwork_schema_registry();
    let start = if root.is_dir() {
        root.to_path_buf()
    } else {
        root.parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| root.to_path_buf())
    };
    let canon_roots: Vec<std::path::PathBuf> = allowed_roots
        .iter()
        .map(|r| std::fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();
    let mut seen_dirs = std::collections::BTreeSet::new();
    for anc in start.ancestors().take(4) {
        if !canon_roots.is_empty() {
            let canon_anc = std::fs::canonicalize(anc).unwrap_or_else(|_| anc.to_path_buf());
            if !canon_roots.iter().any(|r| canon_anc.starts_with(r)) {
                break;
            }
        }
        let eng_dir = anc.join("engines");
        if eng_dir.is_dir() && seen_dirs.insert(eng_dir.clone()) {
            if let Ok(entries) = std::fs::read_dir(&eng_dir) {
                for ent in entries.flatten() {
                    let schema_path = ent.path().join("schema.json");
                    if schema_path.is_file() {
                        if let Ok(raw) = std::fs::read_to_string(&schema_path) {
                            let _ = reg.register_json(&raw);
                        }
                    }
                }
            }
        }
    }
    reg
}

/// Build a [`TargetSchemaRegistry`] preloaded with first-party targets PLUS any custom engine
/// `engines/*/schema.json` discovered at or above `root` (up to 4 ancestors).
pub fn dotwork_schema_registry_for_dir(root: &std::path::Path) -> TargetSchemaRegistry {
    dotwork_schema_registry_for_dir_bounded(root, &[])
}

/// Build a [`LinterRegistry`] preloaded with first-party target linters
/// (`HtmlLinter`, `SwiftUiLinter`, and `ComposeLinter`).
pub fn dotwork_linter_registry() -> LinterRegistry {
    let mut reg = LinterRegistry::new();
    reg.register(HtmlLinter);
    reg.register(SwiftUiLinter);
    reg.register(ComposeLinter);
    reg
}

pub fn skin_target_schema() -> TargetSchema {
    TargetSchema {
        id: "dotwork/skin".to_string(),
        label: "Dotwork GPU Skin".to_string(),
        description: "Portable GPU shader skin compiled to WGSL, Metal MSL, GLSL ES 300, and SPIR-V (.dotwork).".to_string(),
        runtime: TargetRuntimeKind::PortableGpu,
        mountable: true,
        embed_modes: vec![EmbedMode::Layer, EmbedMode::Texture, EmbedMode::Overlay],
        pointer_mode: PointerMode::Passthrough,
        fallback_chain: portable_gpu_fallback_chain(),
        theme_bindings: default_dotwork_theme_bindings(),
        allow_unknown_elements: false,
        supports_child_mounts: true,
        elements: vec![
            ElementSchema::new(
                "Skin",
                "Root skin runtime descriptor",
                &["temporal", "mixSpace", "mix_space", "runtimeClass", "runtime_class", "sizes", "output", "transparent"],
                true,
            )
            .with_role(ElementRole::Document),
            ElementSchema::new(
                "Pass",
                "Shader or compute rendering pass",
                &["id", "kind", "entry", "uses", "stage", "inputs", "output", "feedback", "resize", "clear", "resolution"],
                true,
            ),
            ElementSchema::new(
                "Slot",
                "External media/text slot fed into shader passes",
                &["id", "kind", "label", "required", "default", "fallback"],
                true,
            ),
            ElementSchema::new(
                "Layer",
                "Named compositional layer exposed in Studio",
                &["id", "label", "kind", "params", "states"],
                false,
            ),
        ],
        triggers: vec![
            TriggerSchema::new("tap", "tap", "User tap / click interaction"),
            TriggerSchema::new("pointer", "pointer.down", "Pointer press/hover state"),
            TriggerSchema::new("cue", "cue(\"ripple\")", "Named one-shot interactive cue"),
            TriggerSchema::new("driver-threshold", "scroll > 0.5", "Continuous driver threshold"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
        reserved_props: Vec::new(),
        motion: Some(MotionSchema {
            drivers: vec![
                "time".to_string(),
                "scroll".to_string(),
                "pointer.x".to_string(),
                "pointer.y".to_string(),
                "audio".to_string(),
                "gyro".to_string(),
            ],
            supports_prop_drivers: true,
            motion_functions: vec![
                "spring".to_string(),
                "curve".to_string(),
                "ease".to_string(),
                "linear".to_string(),
            ],
        }),
        ..Default::default()
    }
}

pub fn brushwork_target_schema() -> TargetSchema {
    TargetSchema {
        id: "dotwork/brushwork".to_string(),
        label: "Dotwork Brushwork".to_string(),
        description: "Portable-GPU painterly particle storybooks (single-source Rust engine + Naga WGSL -> MSL / WGSL / GLSL ES 3.00) with 3D entities, sampled paintings, flows, arrows, and wind transitions.".to_string(),
        runtime: TargetRuntimeKind::PortableGpu,
        mountable: true,
        embed_modes: vec![EmbedMode::Layer, EmbedMode::Texture, EmbedMode::Overlay],
        pointer_mode: PointerMode::Interactive,
        fallback_chain: portable_gpu_fallback_chain(),
        theme_bindings: default_dotwork_theme_bindings(),
        allow_unknown_elements: false,
        supports_child_mounts: false,
        elements: vec![
            ElementSchema::new("Book", "Root Brushwork storybook", &["name", "title", "change", "transparent", "look"], true)
                .with_role(ElementRole::Document),
            ElementSchema::new(
                "Backplate",
                "Multiplane painted backdrop layer rendered into the scene G-Buffer behind foreground entities",
                &[
                    "id",
                    "label",
                    "role",
                    "image",
                    "imageUrl",
                    "painting",
                    "color",
                    "depth",
                    "size",
                    "parallax",
                    "parallaxDuration",
                    "drift",
                    "sway",
                    "pulse",
                    "wrap",
                    "opacity",
                    "visible",
                ],
                true,
            ),
            ElementSchema::new(
                "Scene",
                "Beat / scene holding entities (supports `Scene extends base`)",
                &["name", "bg", "ambient", "wind", "look", "paper", "duration", "change", "wide", "after", "brush"],
                false,
            )
            .with_role(ElementRole::Scene),
            ElementSchema::new(
                "Entity",
                "Cast entity with forms, procedural or sampled paintings, flows, and arrows",
                &["kind", "dots", "painting", "source", "label"],
                false,
            ),
            ElementSchema::new(
                "Thread",
                "First-class live 3D particle ribbon tracking sibling scene actors via `follows` and `curve`",
                &["label", "dots"],
                true,
            ),
            ElementSchema::new(
                "Effect",
                "Per-hold continuous 3D motion effect (`move`, `duration`, `returns`) on a placed actor",
                &["move", "duration", "returns"],
                true,
            ),
            ElementSchema::new(
                "Flow",
                "Continuous particle motion flow on an entity",
                &[
                    "kind", "amplitude", "speed", "far", "duration", "direction", "angle",
                    "turns", "strength", "radius", "axis", "scale", "waves", "grain",
                    "loose", "moves", "along", "inner", "ring", "winds", "loops", "foot",
                    "gust", "reverse",
                ],
                true,
            ),
            ElementSchema::new(
                "Arrow",
                "Drawn particle path curve or swirl guide",
                &[
                    "id", "points", "flowSpeed", "spread", "width", "color",
                    "speed", "reach", "swirl", "path", "run", "strung", "vary",
                    "returns", "duration", "brush", "loop", "pace", "size", "opacity",
                ],
                true,
            ),
            ElementSchema::new(
                "Bone",
                "Articulated 3D wing/limb swing hinge on an entity part (supports nested `Joint` children)",
                &["part", "about", "hinge", "axis", "angle", "duration", "phase", "lag", "set", "power", "answers", "rides", "heavy", "sits"],
                false,
            ),
            ElementSchema::new(
                "Swing",
                "Alias for `Bone` (articulated swing hinge on an entity or part)",
                &["part", "about", "hinge", "axis", "angle", "duration", "phase", "lag", "set", "power", "answers", "rides", "heavy", "sits"],
                false,
            ),
            ElementSchema::new(
                "Joint",
                "Flexing secondary bone joint along a `Bone` limb (elbow/wrist/wingtip)",
                &["about", "angle", "set", "late", "soft"],
                true,
            ),
            ElementSchema::new("Remove", "Remove an inherited entity in `Scene extends`", &["id"], true),
        ],
        triggers: vec![
            TriggerSchema::new("tap", "tap", "User tap / click interaction"),
            TriggerSchema::new("cue", "cue(\"gust\")", "Named kinetic wind/motion cue"),
            TriggerSchema::new("scene", "scene(\"act2\")", "Scene activation trigger"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
        reserved_props: Vec::new(),
        instance_args: [
            "at", "size", "on", "as", "change", "enter", "exit", "depth", "palette", "tint",
            "scale", "alpha", "opacity", "turn", "spin", "swing", "stretch", "brush", "density",
            "dots", "arrows", "flows", "curve", "faces", "under", "behind", "inFrontOf", "rides",
            "follows", "runs", "look", "facing", "stay", "from", "into", "form", "paint", "only",
            "still", "solid", "stroke", "body", "arc", "move", "duration", "returns", "lift",
            "shift", "order", "z",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        motion: Some(MotionSchema {
            drivers: vec![
                "time".to_string(),
                "scroll".to_string(),
                "pointer.x".to_string(),
                "pointer.y".to_string(),
                "audio".to_string(),
                "scene.t".to_string(),
            ],
            supports_prop_drivers: true,
            motion_functions: vec![
                "spring".to_string(),
                "curve".to_string(),
                "ease".to_string(),
                "linear".to_string(),
            ],
        }),
        ..Default::default()
    }
}

/// Canonical portable-GPU fallback ladder (`Metal -> WebGPU -> WebGL2 -> StaticSVG -> Calm`).
pub fn portable_gpu_fallback_chain() -> Vec<RendererFallbackTier> {
    TargetSchema {
        runtime: TargetRuntimeKind::PortableGpu,
        ..Default::default()
    }
    .resolved_fallback_chain()
}

/// Canonical reactive theme-token bindings propagated automatically into mounted engines across
/// Web CSS custom properties, SwiftUI `@Environment`, and Jetpack Compose `CompositionLocal`.
pub fn default_dotwork_theme_bindings() -> Vec<ReactiveThemeBinding> {
    let mut target_bindings = std::collections::BTreeMap::new();
    target_bindings.insert("web".to_string(), "--dw-".to_string());
    target_bindings.insert("swiftui".to_string(), "\\.themeValues".to_string());
    target_bindings.insert("compose".to_string(), "LocalThemeValues.current".to_string());
    vec![ReactiveThemeBinding {
        target_bindings,
        token_keys: vec![
            "accent".to_string(),
            "accentInk".to_string(),
            "bg".to_string(),
            "surface".to_string(),
            "text".to_string(),
            "border".to_string(),
        ],
    }]
}

/// Builds a structured portable-engine fallback & reactive theme binding matrix across all
/// mountable non-NativeUi engines registered in `registry` (first-party + `engines/*/schema.json`).
pub fn portable_engine_fallback_matrix(registry: &TargetSchemaRegistry) -> serde_json::Value {
    let mut entries = serde_json::Map::new();
    for schema in registry.list() {
        if !schema.mountable || schema.runtime == TargetRuntimeKind::NativeUi {
            continue;
        }
        let chain: Vec<&'static str> = schema
            .resolved_fallback_chain()
            .into_iter()
            .map(|t| t.as_str())
            .collect();
        let bindings = {
            let explicit = schema.resolved_theme_bindings();
            if explicit.is_empty() {
                default_dotwork_theme_bindings()
            } else {
                explicit
            }
        };
        let target_binding = |k: &str, fallback: &str| -> String {
            bindings
                .first()
                .and_then(|b| b.target_bindings.get(k))
                .cloned()
                .unwrap_or_else(|| fallback.to_string())
        };
        entries.insert(
            schema.id.clone(),
            serde_json::json!({
                "runtime": schema.runtime,
                "fallbackChain": chain,
                "themeBindings": bindings,
                "targets": {
                    "web": {
                        "cssVarPrefix": target_binding("web", "--dw-"),
                        "preferredTier": chain.iter().find(|&&t| matches!(t, "webgpu" | "webgl2" | "canvas2d" | "static-svg" | "calm")).copied().unwrap_or("calm"),
                    },
                    "swiftui": {
                        "environmentPath": target_binding("swiftui", "\\.themeValues"),
                        "preferredTier": chain.iter().find(|&&t| matches!(t, "metal" | "static-svg" | "calm")).copied().unwrap_or("calm"),
                    },
                    "compose": {
                        "compositionLocal": target_binding("compose", "LocalThemeValues.current"),
                        "preferredTier": chain.iter().find(|&&t| matches!(t, "static-svg" | "calm")).copied().unwrap_or("calm"),
                    },
                }
            }),
        );
    }
    serde_json::Value::Object(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_engine_fallback_and_theme_matrix_covers_skin_and_brushwork_only() {
        let reg = dotwork_schema_registry();
        let matrix = portable_engine_fallback_matrix(&reg);
        // NativeUi host targets must NEVER appear as bogus portable engines!
        assert!(matrix.get("html").is_none());
        assert!(matrix.get("swiftui").is_none());
        assert!(matrix.get("compose").is_none());

        let skin = &matrix["dotwork/skin"];
        assert_eq!(
            skin["fallbackChain"],
            serde_json::json!(["metal", "webgpu", "webgl2", "static-svg", "calm"])
        );
        assert_eq!(skin["targets"]["web"]["cssVarPrefix"], "--dw-");
        assert_eq!(skin["targets"]["web"]["preferredTier"], "webgpu");
        assert_eq!(skin["targets"]["swiftui"]["environmentPath"], "\\.themeValues");
        assert_eq!(skin["targets"]["swiftui"]["preferredTier"], "metal");
        assert_eq!(
            skin["targets"]["compose"]["compositionLocal"],
            "LocalThemeValues.current"
        );
        assert_eq!(
            matrix["dotwork/brushwork"]["fallbackChain"],
            serde_json::json!(["metal", "webgpu", "webgl2", "static-svg", "calm"])
        );
    }
}
