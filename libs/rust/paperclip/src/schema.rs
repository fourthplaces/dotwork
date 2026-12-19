//! Pluggable Target Schema registry and multi-altitude `.pc` validator + linter.
//!
//! Validates across every altitude so Studio, CLI, and MCP agents get crisp, actionable
//! diagnostics before runtime:
//! - **Syntax** (`parse_document` / `parse_document_streaming`)
//! - **Target** (pure token files, unknown targets, cross-target style/trigger/mount incompatibility)
//! - **Graph** (unresolved imports/components/mixins/tokens — both `var(...)` and modern bare `ns.tok`, cyclic component graphs)
//! - **Component** (duplicate components/slots, empty render, unknown slots on `insert`, invalid exclusive variant values, unknown props/args)
//! - **Style** (undeclared variant combos)
//! - **Lint** (unused imports, legacy `var(...)` syntax hints)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::PcGraph;
use crate::suggest::{did_you_mean_suffix, format_available_list, suggest_closest};

const MAX_SUGGESTION_CANDIDATES: usize = 8;

/// Common instance-level arguments accepted on every Paperclip component call.
pub const COMMON_INSTANCE_ARGS: &[&str] = &["id", "mode"];

fn is_pascal_case(tag: &str) -> bool {
    tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticAltitude {
    Syntax,
    Target,
    #[default]
    Graph,
    Component,
    Style,
    Lint,
}

/// Machine-actionable byte-span text edit attached to a [`Diagnostic`].
/// When `target_text` is `Some(needle)`, callers locate `needle` inside `source[start_byte..end_byte]`
/// (or on `diagnostic.line` if `start_byte == end_byte`) and replace only that exact token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub start_byte: usize,
    pub end_byte: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_text: Option<String>,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    #[serde(default)]
    pub altitude: DiagnosticAltitude,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<TextEdit>,
}

/// Structural role of a target primitive element within a Paperclip document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElementRole {
    /// Standard visual or compositional element (default).
    #[default]
    Element,
    /// Document-level root wrapper (unwrapped in Layers, excluded from Component inserts).
    Document,
    /// Scene / beat container inside a document root.
    Scene,
}

fn default_arg_type() -> String {
    "string".to_string()
}

/// Typed argument specification declared in a target/engine `schema.json`.
/// Auto-derives Inspector controls, LSP hover/completions, default gizmos, and `engine.d.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArgSpec {
    pub name: String,
    #[serde(default = "default_arg_type", rename = "type")]
    pub arg_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "options")]
    pub enum_values: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Optional gizmo/layout role (`"x" | "y" | "size" | "color" | "text"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "doc")]
    pub description: Option<String>,
}

/// Execution runtime tier declared by a target or engine plugin in `schema.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TargetRuntimeKind {
    /// First-party native UI host target (`html`, `swiftui`, `compose`).
    #[default]
    NativeUi,
    /// Cross-platform GPU engine (`dotwork/skin`, `custom/*` portable-gpu: Metal + WebGPU + WebGL2, zero WebKit).
    PortableGpu,
    /// Browser-only DOM/Canvas2D/WebGL engine (`custom/*` web-dom, `dotwork/brushwork` web).
    WebDom,
    /// Native-SDK-backed platform adapter (e.g. Lottie, Rive, Video, Maps, 3D).
    PlatformAdapter,
}

/// How a target engine can compose with parent/child targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EmbedMode {
    /// Mounts as a child surface (`<DotworkCanvas>` on Web, `DotworkView` on SwiftUI/Compose).
    Layer,
    /// Renders into a zero-copy linear `rgba16float` offscreen texture piped into a parent GPU pass.
    Texture,
    /// Hosts crisp native UI overlays (`html`/`swiftui`/`compose`) over projected anchor rects.
    Overlay,
    /// Wraps real semantic children from a parent target in a 3-layer sandwich
    /// (`underlay` / real `content` / `pointer-events: none` `overlay`).
    Wrapper,
}

/// How a mounted engine arbitrates pointer/touch/Pencil input against surrounding scroll containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PointerMode {
    #[default]
    Passthrough,
    Interactive,
    Capture,
}

/// Per-platform native view mapping for `platform-adapter` plugins (Lottie, Rive, Video, 3D).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAdapterBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Optional argument label used to pass the mounted child `.pc` file's asset stem
    /// (e.g. `"name"` -> `DotworkLottieView(name: "breathing-dot", ...)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_arg: Option<String>,
    /// Optional ordered parameter list matching the native view initializer's parameter order
    /// (prevents Swift/Kotlin argument-order errors when `.pc` call sites pass args in any order).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arg_order: Vec<String>,
}

/// Ordered renderer capability fallback tier for mounted visual engines
/// (`metal -> webgpu -> webgl2 -> canvas2d -> static-svg -> calm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RendererFallbackTier {
    Metal,
    WebGpu,
    WebGl2,
    Canvas2d,
    StaticSvg,
    Calm,
}

impl RendererFallbackTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Metal => "metal",
            Self::WebGpu => "webgpu",
            Self::WebGl2 => "webgl2",
            Self::Canvas2d => "canvas2d",
            Self::StaticSvg => "static-svg",
            Self::Calm => "calm",
        }
    }
}

/// Declarative reactive theme-token binding propagated into mounted engines across host targets.
/// Pure and target-agnostic: concrete target prefixes/expressions live in target adapters.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactiveThemeBinding {
    /// Target-keyed binding expressions (e.g. `"web" -> "--dw-"`, `"swiftui" -> "\\.themeValues"`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub target_bindings: BTreeMap<String, String>,
    /// Semantic token keys forwarded reactively to the mounted engine (e.g. `["accent", "bg", "text"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_keys: Vec<String>,
}

/// Single-source per-instance vertex attribute layout field for `portable-gpu` engines.
/// Generates WGSL struct, zero-alloc TS `Float32Array` writer, Metal `MTLVertexDescriptor`, and WebGL2 pointers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceFieldSpec {
    pub name: String,
    /// Common-subset vertex format (`"f32" | "f32x2" | "f32x3" | "f32x4" | "unorm8x4" | "u32"`).
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementSchema {
    pub tag: String,
    #[serde(default)]
    pub description: String,
    /// Structural role of this element (`element` | `document` | `scene`).
    #[serde(default)]
    pub role: ElementRole,
    /// Allowed argument keys on `Tag(k: v)`. Empty means any key is permitted unless `strict_args` is true.
    #[serde(default)]
    pub allowed_args: Vec<String>,
    /// Rich typed argument specs (preferred over bare `allowed_args` strings for custom/built-in engines).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<ArgSpec>,
    #[serde(default)]
    pub strict_args: bool,
    /// Allowed `style { k: v }` keys (empty = open/unconstrained).
    #[serde(default)]
    pub allowed_styles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerSchema {
    pub kind: String,
    pub example: String,
    pub description: String,
}

/// Engine-provided motion capabilities declared in `schema.json` or native [`TargetSchema`].
/// Keeps Paperclip's `variant` + `transition` + `blend` syntax 100% universal while letting
/// each target engine supply its own drivers, motion functions, and prop-scrubbing support.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionSchema {
    /// Built-in drivers accepted by `blend <driver>` (e.g. `["time", "scroll", "view"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<String>,
    /// Whether numeric component `prop` names can be used directly as `blend <prop>` scrub drivers.
    #[serde(default)]
    pub supports_prop_drivers: bool,
    /// Motion / easing function names natively lowered by this engine (e.g. `spring`, `curve`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub motion_functions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSchema {
    pub id: String,
    pub label: String,
    pub description: String,
    /// Execution runtime tier (`native-ui` | `portable-gpu` | `web-dom` | `platform-adapter`).
    #[serde(default)]
    pub runtime: TargetRuntimeKind,
    /// Whether components authored for this target can be mounted inside compatible parent targets.
    #[serde(default)]
    pub mountable: bool,
    /// Supported cross-target composition modes (`layer`, `texture`, `overlay`, `wrapper`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embed_modes: Vec<EmbedMode>,
    /// Parent target IDs whose real semantic children may be wrapped inside this engine (`["html"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepts_children_from: Vec<String>,
    /// Preferred web rendering medium (`"2d" | "webgl2" | "webgpu" | "dom" | "custom"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    /// Optional CSS-px bleed padding allowing underlay/overlay effects to spill past the content box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bleed: Option<u32>,
    /// Pointer arbitration policy when mounted inside a scrollable page or ScrollView.
    #[serde(default)]
    pub pointer_mode: PointerMode,
    /// Named signals this engine consumes from the shared `SignalBus`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals_in: Vec<String>,
    /// Named signals this engine emits onto the shared `SignalBus`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals_out: Vec<String>,
    /// Optional native bindings per platform (`"web"`, `"swiftui"`, `"compose"`) for `platform-adapter` engines.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform_bindings: BTreeMap<String, PlatformAdapterBinding>,
    /// Ordered runtime renderer fallback ladder (`metal -> webgpu -> webgl2 -> static-svg -> calm`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_chain: Vec<RendererFallbackTier>,
    /// Reactive theme-token bindings propagated into mounted engines across Web, SwiftUI, and Compose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub theme_bindings: Vec<ReactiveThemeBinding>,
    /// Single-source per-instance vertex buffer layout for `portable-gpu` engines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instance_layout: Vec<InstanceFieldSpec>,
    #[serde(default)]
    pub allow_unknown_elements: bool,
    /// When `true`, PascalCase tags not listed in `elements` are accepted as native/companion
    /// views (e.g. SwiftUI `Chart`, `Map`, Compose `GoogleMap`, custom `PencilCanvas`) while
    /// lowercase raw HTML tags (`div`, `span`, `button`) remain strictly rejected.
    #[serde(default)]
    pub allow_pascal_case_elements: bool,
    /// Whether this target can mount components authored for a different target engine.
    #[serde(default)]
    pub supports_child_mounts: bool,
    #[serde(default)]
    pub elements: Vec<ElementSchema>,
    #[serde(default)]
    pub triggers: Vec<TriggerSchema>,
    /// Target-reserved component prop names (e.g. `className`, `style`, `children` for `html`,
    /// or `modifier` for `compose`). Checked by `validate_graph` with zero target hardcoding in core.
    #[serde(default)]
    pub reserved_props: Vec<String>,
    /// Additional target-scoped arguments accepted on every component instance in this target
    /// (e.g. placement/depth/composition args on scene-graph targets). Zero target hardcoding in core.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instance_args: Vec<String>,
    /// Optional engine-provided motion vocabulary (drivers & motion functions for `blend`/`transition`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionSchema>,
    /// When `true` (e.g. `target html`), `style global "<target>"` accepts arbitrary non-empty
    /// target selector strings (audited by `style-global-escape`).
    #[serde(default)]
    pub allow_arbitrary_global_style_targets: bool,
    /// Explicit allowlist of `style global "<target>"` targets supported by this platform
    /// (e.g. `["Button", "TextField", "Toggle"]` for SwiftUI, `["Text", "Link"]` for Compose).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_style_targets: Vec<String>,
}

impl TargetSchema {
    /// Returns the effective ordered renderer fallback ladder for this target engine.
    /// Explicit `fallback_chain` takes precedence; otherwise derived deterministically from `runtime`.
    pub fn resolved_fallback_chain(&self) -> Vec<RendererFallbackTier> {
        if !self.fallback_chain.is_empty() {
            return self.fallback_chain.clone();
        }
        match self.runtime {
            TargetRuntimeKind::PortableGpu => vec![
                RendererFallbackTier::Metal,
                RendererFallbackTier::WebGpu,
                RendererFallbackTier::WebGl2,
                RendererFallbackTier::StaticSvg,
                RendererFallbackTier::Calm,
            ],
            TargetRuntimeKind::WebDom => vec![
                RendererFallbackTier::WebGl2,
                RendererFallbackTier::Canvas2d,
                RendererFallbackTier::StaticSvg,
                RendererFallbackTier::Calm,
            ],
            TargetRuntimeKind::PlatformAdapter => {
                vec![RendererFallbackTier::StaticSvg, RendererFallbackTier::Calm]
            }
            TargetRuntimeKind::NativeUi => Vec::new(),
        }
    }

    /// Returns the declared reactive theme-token bindings for non-NativeUi mountable engines.
    pub fn resolved_theme_bindings(&self) -> Vec<ReactiveThemeBinding> {
        if self.runtime == TargetRuntimeKind::NativeUi || !self.mountable {
            return Vec::new();
        }
        self.theme_bindings.clone()
    }
}

#[derive(Debug, Clone, Default)]
pub struct TargetSchemaRegistry {
    schemas: BTreeMap<String, TargetSchema>,
}

impl TargetSchemaRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, schema: TargetSchema) {
        self.schemas.insert(schema.id.clone(), schema);
    }

    pub fn register_json(&mut self, json: &str) -> Result<(), String> {
        let schema: TargetSchema =
            serde_json::from_str(json).map_err(|e| format!("invalid TargetSchema JSON: {e}"))?;
        self.register(schema);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&TargetSchema> {
        self.schemas.get(id)
    }

    pub fn list(&self) -> Vec<&TargetSchema> {
        self.schemas.values().collect()
    }

    /// Returns `true` when `tag` is registered with `ElementRole::Document` in `target`'s schema.
    pub fn is_document_root(&self, target: &str, tag: &str) -> bool {
        self.schemas.get(target).is_some_and(|schema| {
            schema
                .elements
                .iter()
                .any(|el| el.tag == tag && el.role == ElementRole::Document)
        })
    }

    /// Returns `true` when `tag` is registered with `ElementRole::Scene` in `target`'s schema.
    pub fn is_scene_element(&self, target: &str, tag: &str) -> bool {
        self.schemas.get(target).is_some_and(|schema| {
            schema
                .elements
                .iter()
                .any(|el| el.tag == tag && el.role == ElementRole::Scene)
        })
    }

    /// Compile-time cross-engine composability check (§3.H compatibility matrix).
    /// Returns `Ok(())` when `child_target` may be mounted inside `parent_target`, or `Err(hint)`
    /// with an actionable explanation when the pairing is incompatible (e.g. `web-dom` in `swiftui`).
    pub fn check_mount_compatibility(
        &self,
        parent_target: &str,
        child_target: &str,
    ) -> Result<(), String> {
        if parent_target == child_target || child_target == "any" {
            return Ok(());
        }
        let Some(parent) = self.schemas.get(parent_target) else {
            return Ok(());
        };
        if !parent.supports_child_mounts {
            return Err(format!(
                "Target `{parent_target}` does not support foreign-target child mounts; compose `{child_target}` inside a mount-capable host or use a `{parent_target}` component."
            ));
        }
        let Some(child) = self.schemas.get(child_target) else {
            return Ok(());
        };
        // Native UI targets cannot cross-mount each other (e.g. swiftui inside html, html inside swiftui).
        if parent.runtime == TargetRuntimeKind::NativeUi
            && child.runtime == TargetRuntimeKind::NativeUi
        {
            return Err(format!(
                "Native UI target `{child_target}` cannot mount inside `{parent_target}`; share tokens/types in `target any` and author a `{parent_target}` component."
            ));
        }
        // Web-only (`web-dom`) engines cannot mount inside non-HTML native UI targets (swiftui / compose).
        if parent.runtime == TargetRuntimeKind::NativeUi
            && parent_target != "html"
            && child.runtime == TargetRuntimeKind::WebDom
        {
            return Err(format!(
                "Target `{child_target}` is `web-dom` only and cannot mount inside `{parent_target}` (zero WKWebView policy). Convert it to `portable-gpu` or provide a `{parent_target}` platform-adapter binding."
            ));
        }
        // Platform-adapter engines require an explicit platform binding for the parent target.
        if child.runtime == TargetRuntimeKind::PlatformAdapter
            && parent.runtime == TargetRuntimeKind::NativeUi
        {
            let key = if parent_target == "html" { "web" } else { parent_target };
            if !child.platform_bindings.is_empty() && !child.platform_bindings.contains_key(key) {
                return Err(format!(
                    "Platform-adapter target `{child_target}` has no `{key}` binding in schema.json for `{parent_target}`."
                ));
            }
        }
        Ok(())
    }

    /// Deployment-level capability gate extending [`Self::check_mount_compatibility`].
    ///
    /// Resolves a mount against actual host runtime features (e.g. `js-script-host`, `webgpu`,
    /// `gles3`, `metal`), registered adapters, and interactive-fallback policy:
    /// - Static `poster` fallbacks may ONLY substitute declared decorative surfaces (`requires_interaction == false`).
    /// - In `strict_export` mode, missing required features or unregistered adapters fail closed.
    /// - In dev/editing mode (`strict_export == false`), missing optional registration returns `Warning`.
    pub fn check_deployment_compatibility(
        &self,
        parent_target: &str,
        child_target: &str,
        caps: &DeploymentCapabilities,
        req: &MountDeploymentRequirements,
    ) -> DeploymentCompatibilityOutcome {
        if let Err(msg) = self.check_mount_compatibility(parent_target, child_target) {
            return DeploymentCompatibilityOutcome::Incompatible(msg);
        }

        let child = self.schemas.get(child_target);

        // 1. Check required runtime features (e.g. `js-script-host` for scripted portable-gpu scenes on Android)
        let missing_features: Vec<&str> = req
            .required_features
            .iter()
            .filter(|f| !caps.available_features.contains(f.as_str()))
            .map(String::as_str)
            .collect();

        if !missing_features.is_empty() {
            let missing_list = missing_features.join(", ");
            // Check whether an eligible non-destructive static fallback exists (`static-svg` / `calm` poster)
            let allows_poster_fallback = child
                .map(|c| {
                    c.fallback_chain
                        .iter()
                        .any(|fb| matches!(fb, RendererFallbackTier::StaticSvg | RendererFallbackTier::Calm))
                })
                .unwrap_or(false)
                && req.has_poster_asset;

            if allows_poster_fallback {
                if req.requires_interaction {
                    return DeploymentCompatibilityOutcome::Incompatible(format!(
                        "Target `{child_target}` is missing required runtime feature(s) [{missing_list}] on `{}` and cannot degrade to a static `poster` fallback because the mount exposes required interactive signals/actions.",
                        caps.host_label()
                    ));
                }
                return DeploymentCompatibilityOutcome::DegradedFallback {
                    fallback: "poster".to_string(),
                    warning: format!(
                        "Target `{child_target}` is missing runtime feature(s) [{missing_list}] on `{}`; degrading decorative surface to `poster` fallback.",
                        caps.host_label()
                    ),
                };
            }

            let msg = format!(
                "Target `{child_target}` requires runtime feature(s) [{missing_list}] which are unavailable on `{}`.",
                caps.host_label()
            );
            return if caps.strict_export {
                DeploymentCompatibilityOutcome::Incompatible(msg)
            } else {
                DeploymentCompatibilityOutcome::Warning(msg)
            };
        }

        // 2. Check actual host registration when provided
        if let Some(ref registered) = caps.registered_targets {
            let qualified = req
                .component_name
                .as_deref()
                .map(|c| format!("{child_target}:{c}"));
            let is_registered = registered.contains(child_target)
                || qualified.as_deref().is_some_and(|q| registered.contains(q));
            if !is_registered {
                let msg = format!(
                    "Target `{child_target}` has no registered host adapter/driver on `{}`.",
                    caps.host_label()
                );
                return if caps.strict_export {
                    DeploymentCompatibilityOutcome::Incompatible(msg)
                } else {
                    DeploymentCompatibilityOutcome::Warning(msg)
                };
            }
        }

        DeploymentCompatibilityOutcome::Compatible
    }
}

/// Host deployment capabilities injected by the build driver / runtime (keeps `paperclip` OS-agnostic).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeploymentCapabilities {
    pub ui_backend: String,
    pub os: String,
    pub renderer: String,
    pub available_features: std::collections::BTreeSet<String>,
    pub registered_targets: Option<std::collections::BTreeSet<String>>,
    pub strict_export: bool,
}

impl DeploymentCapabilities {
    pub fn host_label(&self) -> String {
        let mut parts = Vec::new();
        if !self.ui_backend.is_empty() {
            parts.push(self.ui_backend.as_str());
        }
        if !self.os.is_empty() {
            parts.push(self.os.as_str());
        }
        if !self.renderer.is_empty() {
            parts.push(self.renderer.as_str());
        }
        if parts.is_empty() {
            "unknown-host".to_string()
        } else {
            parts.join("/")
        }
    }
}

/// Per-mount requirements checked against [`DeploymentCapabilities`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MountDeploymentRequirements {
    pub component_name: Option<String>,
    pub required_features: std::collections::BTreeSet<String>,
    pub requires_interaction: bool,
    pub has_poster_asset: bool,
}

/// Outcome of deployment-level mount compatibility resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeploymentCompatibilityOutcome {
    Compatible,
    DegradedFallback { fallback: String, warning: String },
    Warning(String),
    Incompatible(String),
}

impl ElementSchema {
    pub fn new(tag: &str, description: &str, allowed_args: &[&str], strict_args: bool) -> Self {
        Self {
            tag: tag.to_string(),
            description: description.to_string(),
            role: ElementRole::Element,
            allowed_args: allowed_args.iter().map(|s| (*s).to_string()).collect(),
            args: Vec::new(),
            strict_args,
            allowed_styles: Vec::new(),
        }
    }

    pub fn with_role(mut self, role: ElementRole) -> Self {
        self.role = role;
        self
    }

    /// All accepted argument names combining `allowed_args` and typed `args`.
    pub fn all_arg_names(&self) -> Vec<String> {
        let mut names = self.allowed_args.clone();
        for spec in &self.args {
            if !names.iter().any(|n| n == &spec.name) {
                names.push(spec.name.clone());
            }
        }
        names
    }

    pub fn accepts_arg(&self, key: &str) -> bool {
        self.allowed_args.iter().any(|a| a == key) || self.args.iter().any(|a| a.name == key)
    }
}

impl TriggerSchema {
    pub fn new(kind: &str, example: &str, description: &str) -> Self {
        Self {
            kind: kind.to_string(),
            example: example.to_string(),
            description: description.to_string(),
        }
    }
}

/// Validate every loaded document in a [`PcGraph`] across all altitudes.
pub fn validate_graph(graph: &PcGraph, registry: &TargetSchemaRegistry) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (file, doc) in &graph.documents {
        let target = doc.effective_target();
        if target == "any" {
            validate_token_file_purity(
                file,
                &doc.styles,
                &doc.triggers,
                &doc.variants,
                &doc.namespaces,
                &mut diags,
            );
            let known_prefixes = collect_token_prefixes(doc);
            let mut used_imports = BTreeSet::new();
            crate::typecheck::validate_document_types(
                graph,
                file,
                doc,
                &mut used_imports,
                &mut diags,
            );
            validate_token_variant_blocks(
                graph,
                file,
                &doc.token_variants,
                &doc.namespaces,
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
            continue;
        }
        let Some(schema) = registry.get(target) else {
            let registered: Vec<String> = registry.list().iter().map(|s| s.id.clone()).collect();
            let dym = did_you_mean_suffix(target, &registered);
            let avail = if registered.is_empty() {
                "Register a TargetSchema for this custom renderer to enable full validation.".to_string()
            } else {
                format!(
                    "Registered targets: {}. Register a schema.json under engines/<name>/ for custom renderers.",
                    format_available_list(&registered, MAX_SUGGESTION_CANDIDATES)
                )
            };
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Target,
                file: file.clone(),
                line: 1,
                col: 1,
                code: "pc.unknown_target".to_string(),
                message: format!("Unregistered target `{target}` (no schema registered).{dym}"),
                hint: Some(avail),
                fix: None,
            });
            continue;
        };

        let known_prefixes = collect_token_prefixes(doc);
        let mut used_imports = BTreeSet::new();
        crate::typecheck::validate_document_types(
            graph,
            file,
            doc,
            &mut used_imports,
            &mut diags,
        );

        for tok in &doc.tokens {
            validate_expr_refs(
                graph,
                file,
                &tok.value,
                tok.span,
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }
        validate_font_decls(file, &doc.fonts, &doc.namespaces, &mut diags);
        for st in &doc.styles {
            validate_style_block(
                graph,
                file,
                target,
                Some(schema),
                true,
                st,
                &BTreeSet::new(),
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }
        validate_namespace_decls(
            graph,
            file,
            target,
            Some(schema),
            &doc.namespaces,
            &known_prefixes,
            &mut used_imports,
            &mut diags,
        );
        validate_token_variant_blocks(
            graph,
            file,
            &doc.token_variants,
            &doc.namespaces,
            &known_prefixes,
            &mut used_imports,
            &mut diags,
        );

        let mut seen_components = BTreeSet::new();
        for comp in &doc.components {
            if !seen_components.insert(comp.name.clone()) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.duplicate_component".to_string(),
                    message: format!("Duplicate component declaration `{}`.", comp.name),
                    hint: Some("Rename or merge one of the duplicate component definitions.".to_string()),
                    fix: None,
                });
            }

            for (_, prop) in comp.all_props() {
                if let Some(ref def) = prop.default {
                    validate_expr_refs(
                        graph,
                        file,
                        def,
                        prop.span,
                        &known_prefixes,
                        &mut used_imports,
                        &mut diags,
                    );
                }
                for constraint in &prop.constraints {
                    validate_expr_refs(
                        graph,
                        file,
                        &constraint.value,
                        constraint.span,
                        &known_prefixes,
                        &mut used_imports,
                        &mut diags,
                    );
                }
            }

            validate_component_triggers(graph, file, target, comp, &mut used_imports, &mut diags);
            validate_component_contract(graph, file, comp, &mut used_imports, &mut diags);
            crate::typecheck::validate_component_types(
                graph,
                file,
                comp,
                schema,
                &mut used_imports,
                &mut diags,
            );
            let declared_variants = collect_declared_variants(comp);
            validate_component_motion(
                graph,
                file,
                comp,
                Some(schema),
                &declared_variants,
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );

            if let Some(ref render) = comp.render {
                let mut seen_slots = BTreeSet::new();
                collect_and_check_duplicate_slots(file, &comp.name, render, &mut seen_slots, &mut diags);
                validate_element(
                    graph,
                    file,
                    doc,
                    render,
                    schema,
                    registry,
                    &declared_variants,
                    &known_prefixes,
                    &mut used_imports,
                    &mut diags,
                );
            } else if comp.scripts.is_empty() {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    altitude: DiagnosticAltitude::Component,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.empty_render".to_string(),
                    message: format!("Component `{}` has no `render` block.", comp.name),
                    hint: Some("Add a `render <element> root { ... }` block or attach a `script(...)` binding.".to_string()),
                    fix: None,
                });
            }
        }

        for frame in &doc.frames {
            validate_element(
                graph,
                file,
                doc,
                frame,
                schema,
                registry,
                &BTreeSet::new(),
                &known_prefixes,
                &mut used_imports,
                &mut diags,
            );
        }

        // Lint: unused imports (only when the file has at least one component/frame/style)
        if !doc.components.is_empty() || !doc.frames.is_empty() || !doc.styles.is_empty() {
            for imp in &doc.imports {
                if !used_imports.contains(&imp.namespace) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Lint,
                        file: file.clone(),
                        line: imp.span.line,
                        col: imp.span.col,
                        code: "pc.unused_import".to_string(),
                        message: format!(
                            "Unused import `{}` from \"{}\".",
                            imp.namespace, imp.path
                        ),
                        hint: Some("Remove the unused import or reference a token, style, or component from it.".to_string()),
                        fix: None,
                    });
                }
            }
        }
    }

    // Graph altitude: detect cyclic component instantiation across all loaded files
    detect_component_cycles(graph, &mut diags);

    // Lint altitude: unused private tokens/components & hardcoded values matching imported tokens
    run_workspace_lints(graph, &mut diags);

    diags
}

fn collect_token_prefixes(doc: &Document) -> BTreeSet<String> {
    let mut prefixes = BTreeSet::new();
    for imp in &doc.imports {
        prefixes.insert(imp.namespace.clone());
    }
    for ns in &doc.namespaces {
        prefixes.insert(ns.name.clone());
    }
    prefixes
}

fn collect_declared_variants(comp: &ComponentDecl) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                set.insert(name.clone());
            }
            VariantKind::Exclusive { states, .. } => {
                for s in states {
                    set.insert(s.clone());
                }
            }
        }
    }
    set
}

fn collect_component_slots(el: &ElementNode, out: &mut BTreeSet<String>) {
    for ch in &el.children {
        match ch {
            ChildNode::Slot { name, children, .. } => {
                out.insert(name.clone());
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_slots(nel, out);
                    }
                }
            }
            ChildNode::Element(cel) => collect_component_slots(cel, out),
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_slots(nel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

/// Collect all declared slots on a component: `slot <name>` nodes inside `render` PLUS
/// `prop <name>[?]: slot` declarations (used by bodyless external `script(...)` components).
pub(crate) fn collect_declared_component_slots(comp: &ComponentDecl, out: &mut BTreeSet<String>) {
    if let Some(ref render) = comp.render {
        collect_component_slots(render, out);
    }
    for (_, p) in comp.all_props() {
        let is_slot = match p.type_expr.as_ref() {
            Some(TypeExpr::Primitive {
                primitive: PrimitiveType::Slot,
            }) => true,
            Some(TypeExpr::Optional { inner }) => matches!(
                inner.as_ref(),
                TypeExpr::Primitive {
                    primitive: PrimitiveType::Slot
                }
            ),
            _ => false,
        };
        if is_slot {
            out.insert(p.name.clone());
        }
    }
}

fn validate_component_contract(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(ref contract_ref) = comp.implements else {
        return;
    };
    if contract_ref.segments.len() > 1 {
        used_imports.insert(contract_ref.segments[0].clone());
    }
    let Some((_t_file, td)) = graph.resolve_type(file, contract_ref) else {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Component,
            file: file.to_string(),
            line: comp.span.line,
            col: comp.span.col,
            code: "pc.contract_not_found".to_string(),
            message: format!(
                "Component `{}` implements unknown type `{}`.",
                comp.name,
                contract_ref.display()
            ),
            hint: Some(
                "Import an untargeted `.pc` file declaring `public type ...Props = { ... }` and check the namespace/name."
                    .to_string(),
            ),
            fix: None,
        });
        return;
    };

    let TypeExpr::Record { ref fields } = td.ty else {
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Component,
            file: file.to_string(),
            line: comp.span.line,
            col: comp.span.col,
            code: "pc.contract_not_record".to_string(),
            message: format!(
                "Component `{}` implements `{}`, which must be a record `public type {} = {{ ... }}`.",
                comp.name,
                contract_ref.display(),
                td.name
            ),
            hint: Some(format!("Define `public type {} = {{ ... }}` as a record of props/variants/slots.", td.name)),
            fix: None,
        });
        return;
    };

    let comp_props: BTreeMap<&str, &PropDecl> = comp
        .all_props()
        .into_iter()
        .map(|(_, p)| (p.name.as_str(), p))
        .collect();
    let mut actual_slots = BTreeSet::new();
    collect_declared_component_slots(comp, &mut actual_slots);

    for field in fields {
        let (inner_ty, is_opt) = match &field.ty {
            TypeExpr::Optional { inner } => (inner.as_ref(), true),
            other => (other, field.optional),
        };

        // 1. Slot field (`trailing?: slot` or `children: slot`) -> must exist in `render` tree!
        if matches!(
            inner_ty,
            TypeExpr::Primitive {
                primitive: PrimitiveType::Slot
            }
        ) {
            if !actual_slots.contains(&field.name) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.contract_missing_slot".to_string(),
                    message: format!(
                        "Component `{}` is missing `slot {}` required by `{}`.",
                        comp.name, field.name, td.name
                    ),
                    hint: Some(format!(
                        "Add `slot {}` inside `{}`'s render tree.",
                        field.name, comp.name
                    )),
                    fix: None,
                });
            }
            continue;
        }

        // 2. Boolean field (`selected?: bool`) -> satisfied by boolean `variant selected` OR `prop selected: bool`!
        if matches!(
            inner_ty,
            TypeExpr::Primitive {
                primitive: PrimitiveType::Bool
            }
        ) {
            let has_bool_variant = comp.variants.iter().any(|v| {
                matches!(&v.kind, VariantKind::Boolean { name, .. } if name == &field.name)
            });
            if has_bool_variant {
                continue;
            }
        }

        // 3. String literal union (`size?: "sm" | "md"`) -> satisfied by exclusive `variant size = sm | md` OR matching prop!
        if let Some(expected_literals) = crate::lower::literal_union_strings(inner_ty) {
            let found_excl = comp.variants.iter().find_map(|v| match &v.kind {
                VariantKind::Exclusive {
                    group, states, ..
                } if group == &field.name => Some((v.span, states)),
                _ => None,
            });
            if let Some((vspan, actual_states)) = found_excl {
                let missing: Vec<&str> = expected_literals
                    .iter()
                    .filter(|st| !actual_states.iter().any(|a| a == *st))
                    .map(String::as_str)
                    .collect();
                if !missing.is_empty() {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: vspan.line,
                        col: vspan.col,
                        code: "pc.contract_variant_mismatch".to_string(),
                        message: format!(
                            "Variant `{}` on `{}` is missing state(s) [{}] required by `{}`.",
                            field.name,
                            comp.name,
                            missing.join(", "),
                            td.name
                        ),
                        hint: Some(format!(
                            "Include all states: `variant {} = {}`.",
                            field.name,
                            expected_literals.join(" | ")
                        )),
                        fix: None,
                    });
                }
                continue;
            }
        }

        // 4. Typed prop match (name + optionality + type compatibility)
        let Some(actual) = comp_props.get(field.name.as_str()) else {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: comp.span.line,
                col: comp.span.col,
                code: "pc.contract_missing_prop".to_string(),
                message: format!(
                    "Component `{}` is missing prop or variant `{}` required by `{}`.",
                    comp.name, field.name, td.name
                ),
                hint: Some(format!(
                    "Add `prop {}: {}` (or matching `variant {}`) on `{}`.",
                    field.name,
                    field.ty.format_inline(),
                    field.name,
                    comp.name
                )),
                fix: None,
            });
            continue;
        };

        let actual_ty = actual.effective_type_expr();
        let actual_inner_opt = actual_ty.as_ref().map(|t| match t {
            TypeExpr::Optional { inner } => (inner.as_ref(), true),
            other => (other, actual.optional),
        });
        let optional_ok = if is_opt {
            actual.optional || actual.default.is_some()
        } else {
            !actual.optional
        };
        let type_ok = match actual_inner_opt {
            Some((a_inner, _)) => a_inner == inner_ty,
            None => true,
        };
        if !optional_ok || !type_ok {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: actual.span.line,
                col: actual.span.col,
                code: "pc.contract_prop_mismatch".to_string(),
                message: format!(
                    "Prop `{}` on `{}` does not match `{}` (expected `{}{}`).",
                    field.name,
                    comp.name,
                    td.name,
                    inner_ty.format_inline(),
                    if is_opt { "?" } else { "" }
                ),
                hint: Some(format!(
                    "Align `prop {}` on `{}` with `{}`.",
                    field.name, comp.name, td.name
                )),
                fix: None,
            });
        }
    }
}

fn collect_and_check_duplicate_slots(
    file: &str,
    comp_name: &str,
    el: &ElementNode,
    seen: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ch in &el.children {
        match ch {
            ChildNode::Slot {
                name,
                children,
                span,
                ..
            } => {
                if !seen.insert(name.clone()) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        code: "pc.duplicate_slot".to_string(),
                        message: format!(
                            "Component `{comp_name}` declares duplicate slot `{name}`."
                        ),
                        hint: Some("Give each slot inside a component a unique name.".to_string()),
                        fix: None,
                    });
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_and_check_duplicate_slots(file, comp_name, nel, seen, diags);
                    }
                }
            }
            ChildNode::Element(cel) => {
                collect_and_check_duplicate_slots(file, comp_name, cel, seen, diags);
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_and_check_duplicate_slots(file, comp_name, nel, seen, diags);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_element(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
    el: &ElementNode,
    schema: &TargetSchema,
    registry: &TargetSchemaRegistry,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let target = doc.effective_target();
    for st in &el.styles {
        validate_style_block(
            graph,
            file,
            target,
            Some(schema),
            false,
            st,
            declared_variants,
            known_prefixes,
            used_imports,
            diags,
        );
    }

    for (arg_key, arg_expr) in &el.args {
        if arg_key == "mode" {
            validate_mode_arg(graph, file, arg_expr, el.span, known_prefixes, used_imports, diags);
        } else {
            validate_expr_refs(graph, file, arg_expr, el.span, known_prefixes, used_imports, diags);
        }
    }

    if let Some(ref ns) = el.namespace {
        used_imports.insert(ns.clone());
    }

    let resolved_component = graph.resolve_component(file, el.namespace.as_deref(), &el.tag);
    if let Some((ref target_file, target_comp)) = resolved_component {
        // Cross-target child mount compatibility check
        if let Some(target_doc) = graph.documents.get(target_file.as_str()) {
            let child_target = target_doc.effective_target();
            if child_target != "any" && child_target != target {
                if let Err(hint) = registry.check_mount_compatibility(target, child_target) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Target,
                        file: file.to_string(),
                        line: el.span.line,
                        col: el.span.col,
                        code: "pc.incompatible_child_target".to_string(),
                        message: format!(
                            "Cannot mount `{}` (target `{child_target}`) inside target `{target}`.",
                            target_comp.name
                        ),
                        hint: Some(hint),
                        fix: None,
                    });
                } else if !el.children.is_empty() {
                    let child_wraps_parent = registry.get(child_target).is_some_and(|cs| {
                        cs.embed_modes.contains(&EmbedMode::Wrapper)
                            || cs
                                .accepts_children_from
                                .iter()
                                .any(|p| p == target || p == "any" || p == "*")
                    });
                    if !child_wraps_parent {
                        let mut target_slots = BTreeSet::new();
                        collect_declared_component_slots(target_comp, &mut target_slots);
                        if target_slots.is_empty() {
                            diags.push(Diagnostic {
                                severity: DiagnosticSeverity::Warning,
                                altitude: DiagnosticAltitude::Component,
                                file: file.to_string(),
                                line: el.span.line,
                                col: el.span.col,
                                code: "pc.mount_children_ignored".to_string(),
                                message: format!(
                                    "Cross-target mount `{}` (target `{child_target}`) declares no slots, so its child elements will be ignored.",
                                    target_comp.name
                                ),
                                hint: Some("Pass values via named props or style the mount box with `style { ... }`.".to_string()),
                                fix: None,
                            });
                        }
                    }
                }
            }
        }
        validate_component_instance_args(file, el, target_comp, schema, diags);
        crate::typecheck::validate_instance_arg_types(
            graph,
            file,
            el,
            &target_file,
            target_comp,
            diags,
        );
        validate_component_instance_inserts(file, el, target_comp, diags);
        validate_component_instance_overrides(
            graph,
            file,
            target,
            Some(schema),
            el,
            &target_file,
            target_comp,
            declared_variants,
            known_prefixes,
            used_imports,
            diags,
        );
    } else if let Some(ref ns) = el.namespace {
        if graph.resolve_import_doc(file, ns).is_none() {
            let (best_alias, aliases) = graph.suggest_import_alias(file, ns);
            let dym = best_alias
                .as_deref()
                .map(|b| format!(" Did you mean import alias `{b}`?"))
                .unwrap_or_default();
            let hint = if aliases.is_empty() {
                format!(
                    "No imports declared in this file. Add `import \"./...\" as {ns}` at the top."
                )
            } else {
                format!(
                    "Imported aliases: {}.",
                    format_available_list(&aliases, MAX_SUGGESTION_CANDIDATES)
                )
            };
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.unknown_component".to_string(),
                message: format!(
                    "Unknown imported component `{ns}.{}`: import alias `{ns}` is not declared.{dym}",
                    el.tag
                ),
                hint: Some(hint),
                fix: None,
            });
        } else if graph.has_private_component(file, ns, &el.tag) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.unknown_component".to_string(),
                message: format!(
                    "Unknown imported component `{ns}.{}`: component `{}` exists in `{ns}` but is not marked `public`.",
                    el.tag, el.tag
                ),
                hint: Some(format!("Mark `public component {}` in `{ns}` to export it.", el.tag)),
                fix: None,
            });
        } else {
            let (best_comp, available) = graph.suggest_component(file, Some(ns), &el.tag);
            let dym = best_comp
                .as_deref()
                .map(|b| format!(" Did you mean `{b}`?"))
                .unwrap_or_default();
            let hint = if available.is_empty() {
                format!(
                    "Import `{ns}` exports no `public component`s. Ensure the target component is marked `public`."
                )
            } else {
                format!(
                    "Available components in `{ns}`: {}.",
                    format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
                )
            };
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Graph,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.unknown_component".to_string(),
                message: format!("Unknown imported component `{ns}.{}`.{dym}", el.tag),
                hint: Some(hint),
                fix: None,
            });
        }
    } else if let Some(elem_schema) = schema.elements.iter().find(|e| e.tag == el.tag) {
        if elem_schema.strict_args {
            let allowed = elem_schema.all_arg_names();
            for (k, _) in &el.args {
                if !elem_schema.accepts_arg(k) {
                    let dym = did_you_mean_suffix(k, &allowed);
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: el.span.line,
                        col: el.span.col,
                        code: "pc.invalid_arg".to_string(),
                        message: format!(
                            "`{}` in target `{}` does not accept argument `{k}`.{dym}",
                            el.tag, schema.id
                        ),
                        hint: Some(format!("Allowed arguments: {}", allowed.join(", "))),
                        fix: None,
                    });
                }
            }
        }
    } else if !schema.allow_unknown_elements
        && !(schema.allow_pascal_case_elements && is_pascal_case(&el.tag))
        && !doc.components.iter().any(|c| c.name == el.tag)
    {
        let mut all_candidates: Vec<String> =
            schema.elements.iter().map(|e| e.tag.clone()).collect();
        all_candidates.extend(graph.available_components(file, None));
        let dym = did_you_mean_suffix(&el.tag, &all_candidates);
        let avail_comps = graph.available_components(file, None);
        let mut hint_parts = Vec::new();
        if !schema.elements.is_empty() {
            hint_parts.push(format!(
                "Built-in elements for `{}`: {}",
                schema.id,
                schema
                    .elements
                    .iter()
                    .map(|e| e.tag.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !avail_comps.is_empty() {
            hint_parts.push(format!(
                "Available components: {}",
                format_available_list(&avail_comps, MAX_SUGGESTION_CANDIDATES)
            ));
        }
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            code: "pc.unknown_element".to_string(),
            message: format!(
                "Unknown element `{}` for target `{}`.{dym}",
                el.tag, schema.id
            ),
            hint: if hint_parts.is_empty() {
                None
            } else {
                Some(hint_parts.join(". "))
            },
            fix: None,
        });
    } else if schema.allow_unknown_elements
        && is_pascal_case(&el.tag)
        && !schema.elements.is_empty()
        && schema.elements.iter().all(|e| !is_pascal_case(&e.tag))
        && !doc.components.iter().any(|c| c.name == el.tag)
    {
        let (best_comp, available) = graph.suggest_component(file, None, &el.tag);
        let dym = best_comp
            .as_deref()
            .map(|b| format!(" Did you mean `{b}`?"))
            .unwrap_or_default();
        let hint = if available.is_empty() {
            format!("Declare `component {}` in this file or import it via `import \"./...\" as alias`.", el.tag)
        } else {
            format!(
                "Available components: {}.",
                format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
            )
        };
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: el.span.line,
            col: el.span.col,
            code: "pc.unknown_component".to_string(),
            message: format!("Unknown component `{}`.{dym}", el.tag),
            hint: Some(hint),
            fix: None,
        });
    }

    validate_child_parent_placement(
        graph,
        file,
        el,
        resolved_component.map(|(_, c)| c.name.as_str()),
        diags,
    );

    for ch in &el.children {
        match ch {
            ChildNode::Element(child_el) => {
                validate_element(
                    graph,
                    file,
                    doc,
                    child_el,
                    schema,
                    registry,
                    declared_variants,
                    known_prefixes,
                    used_imports,
                    diags,
                );
            }
            ChildNode::Text { styles, .. } => {
                for st in styles {
                    validate_style_block(
                        graph,
                        file,
                        target,
                        Some(schema),
                        false,
                        st,
                        declared_variants,
                        known_prefixes,
                        used_imports,
                        diags,
                    );
                }
            }
            ChildNode::Slot {
                styles, children, ..
            } => {
                for st in styles {
                    validate_style_block(
                        graph,
                        file,
                        target,
                        Some(schema),
                        false,
                        st,
                        declared_variants,
                        known_prefixes,
                        used_imports,
                        diags,
                    );
                }
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        validate_element(
                            graph,
                            file,
                            doc,
                            nel,
                            schema,
                            registry,
                            declared_variants,
                            known_prefixes,
                            used_imports,
                            diags,
                        );
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        validate_element(
                            graph,
                            file,
                            doc,
                            nel,
                            schema,
                            registry,
                            declared_variants,
                            known_prefixes,
                            used_imports,
                            diags,
                        );
                    }
                }
            }
        }
    }
}

fn extract_doc_name_list(doc: &DocComment, ann_name: &str) -> Vec<String> {
    let Some(ann) = doc.annotation(ann_name) else {
        return Vec::new();
    };
    ann.args
        .iter()
        .filter_map(|a| a.value.as_str_like().map(str::to_string))
        .filter(|s| !s.is_empty())
        .collect()
}

fn validate_child_parent_placement(
    graph: &PcGraph,
    file: &str,
    parent_el: &ElementNode,
    parent_comp_name: Option<&str>,
    diags: &mut Vec<Diagnostic>,
) {
    let parent_label = parent_comp_name.unwrap_or(parent_el.tag.as_str());
    let mut check_child = |child_el: &ElementNode| {
        if let Some((_, child_comp)) =
            graph.resolve_component(file, child_el.namespace.as_deref(), &child_el.tag)
        {
            if let Some(ref doc) = child_comp.doc {
                let allowed_parents = extract_doc_name_list(doc, "parent");
                if !allowed_parents.is_empty()
                    && !parent_comp_name.is_some_and(|p| allowed_parents.iter().any(|a| a == p))
                {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: child_el.span.line,
                        col: child_el.span.col,
                        code: "pc.invalid_parent_placement".to_string(),
                        message: format!(
                            "Component `{}` expects to be placed inside {} (found inside `{parent_label}`).",
                            child_comp.name,
                            allowed_parents
                                .iter()
                                .map(|p| format!("`{p}`"))
                                .collect::<Vec<_>>()
                                .join(" or ")
                        ),
                        hint: Some(format!(
                            "Move `{}` inside one of: {}.",
                            child_comp.name,
                            allowed_parents.join(", ")
                        )),
                        fix: None,
                    });
                }
            }
        }
    };

    for ch in &parent_el.children {
        match ch {
            ChildNode::Element(child_el) => check_child(child_el),
            ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(child_el) = sub {
                        check_child(child_el);
                    }
                }
            }
            ChildNode::Slot { .. } | ChildNode::Text { .. } => {}
        }
    }
}

fn validate_component_instance_inserts(
    file: &str,
    el: &ElementNode,
    target_comp: &ComponentDecl,
    diags: &mut Vec<Diagnostic>,
) {
    let mut declared_slots = BTreeSet::new();
    collect_declared_component_slots(target_comp, &mut declared_slots);
    let slot_list: Vec<String> = declared_slots.iter().cloned().collect();
    let mut slot_accepts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, p) in target_comp.all_props() {
        if let Some(ref doc) = p.doc {
            let acc = extract_doc_name_list(doc, "accepts");
            if !acc.is_empty() {
                slot_accepts.insert(p.name.clone(), acc);
            }
        }
    }

    let check_slot_children = |slot_name: &str, children: &[ChildNode], diags: &mut Vec<Diagnostic>| {
        let Some(allowed) = slot_accepts.get(slot_name) else {
            return;
        };
        for node in children {
            if let ChildNode::Element(child_el) = node {
                if child_el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    && !allowed.iter().any(|a| a == &child_el.tag)
                {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: child_el.span.line,
                        col: child_el.span.col,
                        code: "pc.invalid_slot_child".to_string(),
                        message: format!(
                            "Slot `{}.{slot_name}` expects {}, but received `{}`.",
                            target_comp.name,
                            allowed
                                .iter()
                                .map(|a| format!("`{a}`"))
                                .collect::<Vec<_>>()
                                .join(", "),
                            child_el.tag
                        ),
                        hint: Some(format!(
                            "Allowed components for `{}.{slot_name}`: {}.",
                            target_comp.name,
                            allowed.join(", ")
                        )),
                        fix: None,
                    });
                }
            }
        }
    };

    for ch in &el.children {
        if let ChildNode::Insert { name, span, children, .. } = ch {
            if !declared_slots.contains(name) {
                let dym = did_you_mean_suffix(name, &slot_list);
                let hint = if slot_list.is_empty() {
                    format!("Component `{}` does not declare any `slot`s.", target_comp.name)
                } else {
                    format!(
                        "Available slots on `{}`: {}.",
                        target_comp.name,
                        format_available_list(&slot_list, MAX_SUGGESTION_CANDIDATES)
                    )
                };
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Component,
                    file: file.to_string(),
                    line: span.line,
                    col: span.col,
                    code: "pc.unknown_slot".to_string(),
                    message: format!(
                        "Component `{}` has no slot named `{name}`.{dym}",
                        target_comp.name
                    ),
                    hint: Some(hint),
                    fix: None,
                });
            } else {
                check_slot_children(name, children, diags);
            }
        }
    }
    if slot_accepts.contains_key("children") {
        check_slot_children("children", &el.children, diags);
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_component_instance_overrides(
    graph: &PcGraph,
    file: &str,
    current_target: &str,
    schema: Option<&TargetSchema>,
    el: &ElementNode,
    target_file: &str,
    target_comp: &ComponentDecl,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    // Variant styles inside `override ... { style variant <v> { ... } }` may reference
    // either the target component's declared variants OR caller/document variants.
    let mut override_variants = declared_variants.clone();
    for v in &target_comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                override_variants.insert(name.clone());
            }
            VariantKind::Exclusive { group, states, .. } => {
                override_variants.insert(group.clone());
                for st in states {
                    override_variants.insert(st.clone());
                }
            }
        }
    }

    for ov in &el.overrides {
        if target_comp.render.is_none() && !target_comp.scripts.is_empty() {
            let path_display = ov.path.join(".");
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: ov.span.line,
                col: ov.span.col,
                code: "pc.override_external_component".to_string(),
                message: format!(
                    "Cannot `override {path_display}` inside external component `{}`.",
                    target_comp.name
                ),
                hint: Some(format!(
                    "`{}` is an external script-backed component with an opaque interior; configure it via props, `insert <slot>`, or outer `style {{ ... }}`.",
                    target_comp.name
                )),
                fix: None,
            });
            continue;
        }
        if !graph.resolve_override_path(target_file, target_comp, &ov.path) {
            let path_display = ov.path.join(".");
            let (best, available) =
                graph.suggest_override_target(target_file, target_comp, &ov.path);
            let dym = best
                .as_deref()
                .map(|b| format!(" Did you mean `{b}`?"))
                .unwrap_or_default();
            let hint = if available.is_empty() {
                format!(
                    "Component `{}` has no named descendant elements to override. Give an element a name like `div header {{ ... }}`.",
                    target_comp.name
                )
            } else {
                format!(
                    "Available override targets on `{}`: {}.",
                    target_comp.name,
                    format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
                )
            };
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: ov.span.line,
                col: ov.span.col,
                code: "pc.unknown_override_target".to_string(),
                message: format!(
                    "Invalid `override {path_display}` target on component `{}`.{dym}",
                    target_comp.name
                ),
                hint: Some(hint),
                fix: None,
            });
        }
        for st in &ov.styles {
            validate_style_block(
                graph,
                file,
                current_target,
                schema,
                false,
                st,
                &override_variants,
                known_prefixes,
                used_imports,
                diags,
            );
        }
        for (_, attr_expr) in &ov.attrs {
            validate_expr_refs(
                graph,
                file,
                attr_expr,
                ov.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
        if let Some(ref txt) = ov.text {
            validate_expr_refs(
                graph,
                file,
                txt,
                ov.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
    }
}

type ComponentKey = (String, String);
type ComponentEdge = (String, String, Span);
type ComponentAdj = BTreeMap<ComponentKey, Vec<ComponentEdge>>;

fn detect_component_cycles(graph: &PcGraph, diags: &mut Vec<Diagnostic>) {
    let mut adj: ComponentAdj = BTreeMap::new();
    for (file, doc) in &graph.documents {
        for comp in &doc.components {
            let mut edges = Vec::new();
            if let Some(ref render) = comp.render {
                collect_component_edges(graph, file, render, &mut edges);
            }
            adj.insert((file.clone(), comp.name.clone()), edges);
        }
    }

    let mut visited = BTreeSet::new();
    let mut reported_cycles = BTreeSet::new();
    for node in adj.keys().cloned().collect::<Vec<_>>() {
        if visited.contains(&node) {
            continue;
        }
        let mut stack = Vec::new();
        let mut on_stack = BTreeSet::new();
        dfs_cycle(
            &node,
            &adj,
            &mut visited,
            &mut on_stack,
            &mut stack,
            &mut reported_cycles,
            diags,
        );
    }
}

fn collect_component_edges(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    out: &mut Vec<(String, String, Span)>,
) {
    if let Some((target_file, target_comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        out.push((target_file, target_comp.name.clone(), el.span));
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => collect_component_edges(graph, file, cel, out),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_component_edges(graph, file, nel, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn dfs_cycle(
    node: &ComponentKey,
    adj: &ComponentAdj,
    visited: &mut BTreeSet<ComponentKey>,
    on_stack: &mut BTreeSet<ComponentKey>,
    stack: &mut Vec<ComponentKey>,
    reported: &mut BTreeSet<ComponentKey>,
    diags: &mut Vec<Diagnostic>,
) {
    visited.insert(node.clone());
    on_stack.insert(node.clone());
    stack.push(node.clone());

    if let Some(edges) = adj.get(node) {
        for (target_file, target_comp, span) in edges {
            let next = (target_file.clone(), target_comp.clone());
            if on_stack.contains(&next) {
                if reported.insert((node.0.clone(), format!("{}->{}", node.1, next.1))) {
                    let cycle_chain: Vec<String> = stack
                        .iter()
                        .skip_while(|k| *k != &next)
                        .map(|(_, name)| name.clone())
                        .chain(std::iter::once(next.1.clone()))
                        .collect();
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Graph,
                        file: node.0.clone(),
                        line: span.line,
                        col: span.col,
                        code: "pc.cyclic_component".to_string(),
                        message: format!(
                            "Cyclic component instantiation detected: {}.",
                            cycle_chain.join(" -> ")
                        ),
                        hint: Some("Break the cycle with a `slot` instead of instantiating the component recursively.".to_string()),
                        fix: None,
                    });
                }
            } else if !visited.contains(&next) {
                dfs_cycle(&next, adj, visited, on_stack, stack, reported, diags);
            }
        }
    }

    stack.pop();
    on_stack.remove(node);
}

fn validate_font_decls(
    file: &str,
    fonts: &[FontDecl],
    namespaces: &[NamespaceDecl],
    diags: &mut Vec<Diagnostic>,
) {
    for font in fonts {
        let has_src = font.prop("src").is_some();
        let has_url = font.prop("url").is_some() || font.prop("stylesheet").is_some();
        if !has_src && !has_url {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: font.span.line,
                col: font.span.col,
                code: "pc.font_missing_source".to_string(),
                message: format!("Font `{}` must declare `src` (local font file) or `url` (web stylesheet).", font.name),
                hint: Some("Add `src: asset(\"./fonts/MyFont.woff2\")` or `url: \"https://fonts.googleapis.com/...\"`.".to_string()),
                fix: None,
            });
        }
    }
    for ns in namespaces {
        validate_font_decls(file, &ns.fonts, &ns.namespaces, diags);
    }
}

fn validate_token_file_purity(
    file: &str,
    styles: &[StyleBlock],
    triggers: &[TriggerDecl],
    variants: &[DocVariantDecl],
    namespaces: &[NamespaceDecl],
    diags: &mut Vec<Diagnostic>,
) {
    for st in styles {
        let name = st.name.as_deref().unwrap_or("<style>");
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Target,
            file: file.to_string(),
            line: st.span.line,
            col: st.span.col,
            code: "pc.token_file_forbids_engine_decl".to_string(),
            message: format!(
                "Untargeted token file cannot declare `style {name}` (styles are engine-specific)."
            ),
            hint: Some(
                "Keep token files pure `token`s so every engine can share them, or add `target <engine>` to declare styles."
                    .to_string(),
            ),
            fix: None,
        });
    }
    for tr in triggers {
        if !is_universal_trigger_combos(&tr.combos) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Target,
                file: file.to_string(),
                line: tr.span.line,
                col: tr.span.col,
                code: "pc.token_file_forbids_engine_decl".to_string(),
                message: format!(
                    "Untargeted token file cannot declare engine-specific `trigger {}`.",
                    tr.name
                ),
                hint: Some(
                    "Use universal queries (`viewport.width < 640px`, `system.contrast == \"more\"`, `input.pointer == \"coarse\"`) in token files, or move CSS triggers into a `target html` file."
                        .to_string(),
                ),
                fix: None,
            });
        }
    }
    for dv in variants {
        if !dv.triggers.is_empty() && !is_universal_trigger_combos(&dv.triggers) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Target,
                file: file.to_string(),
                line: dv.span.line,
                col: dv.span.col,
                code: "pc.token_file_forbids_engine_decl".to_string(),
                message: format!(
                    "Untargeted token file cannot attach engine-specific `trigger {{ ... }}` to `variant {}`.",
                    dv.name
                ),
                hint: Some(
                    "Use universal queries (`viewport.width < 640px`, `system.colorScheme == \"dark\"`) in token files, or attach CSS triggers in a `target html` file."
                        .to_string(),
                ),
                fix: None,
            });
        }
    }
    for ns in namespaces {
        validate_token_file_purity(
            file,
            &ns.styles,
            &ns.triggers,
            &ns.variants,
            &ns.namespaces,
            diags,
        );
    }
}

fn validate_token_variant_blocks(
    graph: &PcGraph,
    file: &str,
    blocks: &[TokenVariantBlock],
    namespaces: &[NamespaceDecl],
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for block in blocks {
        for and_group in &block.variant_combos {
            for vpath in and_group {
                if let Some(first) = vpath.segments.first() {
                    if vpath.segments.len() >= 2 {
                        used_imports.insert(first.clone());
                    }
                }
                if graph.resolve_doc_variant(file, vpath).is_none() {
                    let available = graph.available_doc_variants(file, None);
                    let dym = did_you_mean_suffix(&vpath.display(), &available);
                    let hint = if available.is_empty() {
                        format!(
                            "Declare `public variant {}` at document scope or import it.",
                            vpath.segments.last().map(String::as_str).unwrap_or("mode")
                        )
                    } else {
                        format!(
                            "Available document variants: {}.",
                            format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
                        )
                    };
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Graph,
                        file: file.to_string(),
                        line: block.span.line,
                        col: block.span.col,
                        code: "pc.unknown_variant".to_string(),
                        message: format!(
                            "`token variant {}` references undeclared variant `{}`.{dym}",
                            vpath.display(),
                            vpath.display()
                        ),
                        hint: Some(hint),
                        fix: None,
                    });
                }
            }
        }
        for ov in &block.overrides {
            if ov.target.segments.len() >= 2 {
                used_imports.insert(ov.target.segments[0].clone());
            }
            if graph.resolve_token(file, &ov.target).is_none() {
                diags.push(build_unknown_token_diag(
                    graph,
                    file,
                    &ov.target,
                    false,
                    Some("`token variant` cannot override unknown token"),
                    ov.span,
                ));
            }
            validate_expr_refs(
                graph,
                file,
                &ov.value,
                ov.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
    }
    for ns in namespaces {
        validate_token_variant_blocks(
            graph,
            file,
            &ns.token_variants,
            &ns.namespaces,
            known_prefixes,
            used_imports,
            diags,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_namespace_decls(
    graph: &PcGraph,
    file: &str,
    target: &str,
    schema: Option<&TargetSchema>,
    namespaces: &[NamespaceDecl],
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for ns in namespaces {
        for tok in &ns.tokens {
            validate_expr_refs(
                graph,
                file,
                &tok.value,
                tok.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
        for st in &ns.styles {
            validate_style_block(
                graph,
                file,
                target,
                schema,
                true,
                st,
                &BTreeSet::new(),
                known_prefixes,
                used_imports,
                diags,
            );
        }
        validate_namespace_decls(
            graph,
            file,
            target,
            schema,
            &ns.namespaces,
            known_prefixes,
            used_imports,
            diags,
        );
    }
}

fn validate_component_motion(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    schema: Option<&TargetSchema>,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let prop_names: BTreeSet<String> = comp
        .all_props()
        .into_iter()
        .map(|(_, p)| p.name.clone())
        .collect();
    let variant_list: Vec<String> = declared_variants.iter().cloned().collect();

    let check_state = |state: &str, span: Span, context: &str, diags: &mut Vec<Diagnostic>| {
        if state == "*"
            || state == "base"
            || declared_variants.contains(state)
            || crate::ast::is_lifecycle_variant_name(state)
            || crate::ast::is_portable_trigger_name(state)
        {
            return;
        }
        let dym = did_you_mean_suffix(state, &variant_list);
        diags.push(Diagnostic {
            severity: DiagnosticSeverity::Warning,
            altitude: DiagnosticAltitude::Component,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_motion_variant".to_string(),
            message: format!(
                "{context} in component `{}` references undeclared variant `{state}`.{dym}",
                comp.name
            ),
            hint: Some(format!("Declare `variant {state}` inside `{}`.", comp.name)),
            fix: None,
        });
    };

    for tr in &comp.transitions {
        if let Some(ref ext) = tr.extends {
            if let Some(head) = ext.segments.first() {
                if ext.segments.len() >= 2 {
                    used_imports.insert(head.clone());
                }
            }
            if graph.resolve_transition(file, ext).is_none() {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Graph,
                    file: file.to_string(),
                    line: tr.span.line,
                    col: tr.span.col,
                    code: "pc.unresolved_transition".to_string(),
                    message: format!(
                        "Unresolved transition preset `{}` in `extends` of component `{}`.",
                        ext.display(),
                        comp.name
                    ),
                    hint: Some(format!(
                        "Declare `public transition {} {{ ... }}` or import the file defining it.",
                        ext.segments.last().map(String::as_str).unwrap_or("preset")
                    )),
                    fix: None,
                });
            }
        }
        for prop in &tr.props {
            validate_expr_refs(
                graph,
                file,
                &prop.value,
                prop.span,
                known_prefixes,
                used_imports,
                diags,
            );
        }
        for stop in &tr.stops {
            check_state(&stop.state, tr.span, "transition stop", diags);
            if let Some(ref easing) = stop.easing {
                validate_expr_refs(
                    graph,
                    file,
                    easing,
                    tr.span,
                    known_prefixes,
                    used_imports,
                    diags,
                );
            }
        }
    }

    for blend in &comp.blends {
        for stop in &blend.stops {
            check_state(&stop.state, blend.span, &format!("blend `{}` stop", blend.driver), diags);
            if let Some(ref easing) = stop.easing {
                validate_expr_refs(
                    graph,
                    file,
                    easing,
                    blend.span,
                    known_prefixes,
                    used_imports,
                    diags,
                );
            }
        }
        for prop in &blend.props {
            if prop.name == "when" {
                if let Some(v) = prop.value.as_str_like() {
                    check_state(v, prop.span, &format!("blend `{}` when", blend.driver), diags);
                }
            } else {
                validate_expr_refs(
                    graph,
                    file,
                    &prop.value,
                    prop.span,
                    known_prefixes,
                    used_imports,
                    diags,
                );
            }
        }
        if let Some(motion) = schema.and_then(|s| s.motion.as_ref()) {
            if !motion.drivers.is_empty() {
                let matches_builtin = motion.drivers.iter().any(|d| d == &blend.driver)
                    || blend.driver.starts_with("scroll")
                    || blend.driver.starts_with("view");
                let matches_prop =
                    motion.supports_prop_drivers && prop_names.contains(&blend.driver);
                if !matches_builtin && !matches_prop {
                    let mut candidates: Vec<String> = motion.drivers.clone();
                    if motion.supports_prop_drivers {
                        candidates.extend(prop_names.iter().cloned());
                    }
                    let dym = did_you_mean_suffix(&blend.driver, &candidates);
                    let avail = format_available_list(&motion.drivers, MAX_SUGGESTION_CANDIDATES);
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        altitude: DiagnosticAltitude::Target,
                        file: file.to_string(),
                        line: blend.span.line,
                        col: blend.span.col,
                        code: "pc.unknown_blend_driver".to_string(),
                        message: format!(
                            "Unknown blend driver `{}` for target `{}`.{dym}",
                            blend.driver,
                            schema.map(|s| s.id.as_str()).unwrap_or("unknown")
                        ),
                        hint: Some(format!(
                            "Supported drivers: {avail}{}.",
                            if motion.supports_prop_drivers {
                                " (or any numeric component prop)"
                            } else {
                                ""
                            }
                        )),
                        fix: None,
                    });
                }
            }
        }
    }
}

fn validate_component_triggers(
    graph: &PcGraph,
    file: &str,
    current_target: &str,
    comp: &ComponentDecl,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for v in &comp.variants {
        let combos = match &v.kind {
            VariantKind::Boolean { triggers, .. } | VariantKind::Exclusive { triggers, .. } => {
                triggers
            }
        };
        for combo in combos {
            for atom in combo {
                if let TriggerAtom::Reference(path) = atom {
                    if let Some(first) = path.segments.first() {
                        used_imports.insert(first.clone());
                    }
                    if let Some((owner_file, _)) = graph.resolve_trigger(file, path) {
                        if let Some(owner_doc) = graph.documents.get(&owner_file) {
                            let owner_target = owner_doc.effective_target();
                            if owner_target != "any" && owner_target != current_target {
                                diags.push(Diagnostic {
                                    severity: DiagnosticSeverity::Error,
                                    altitude: DiagnosticAltitude::Target,
                                    file: file.to_string(),
                                    line: v.span.line,
                                    col: v.span.col,
                                    code: "pc.cross_target_trigger".to_string(),
                                    message: format!(
                                        "Cannot use trigger `{}` from target `{owner_target}` inside target `{current_target}`.",
                                        path.display()
                                    ),
                                    hint: Some(format!(
                                        "Triggers must come from a `{current_target}` file."
                                    )),
                                    fix: None,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_style_block(
    graph: &PcGraph,
    file: &str,
    current_target: &str,
    schema: Option<&TargetSchema>,
    is_document_root: bool,
    style: &StyleBlock,
    declared_variants: &BTreeSet<String>,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    if let Some(ref gt) = style.global_target {
        let trimmed = gt.trim();
        if is_document_root {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Style,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.top_level_global_style".to_string(),
                message: format!(
                    "Bare top-level `style global \"{trimmed}\"` is forbidden in Paperclip."
                ),
                hint: Some(
                    "Anchor `style global` inside a `slot`, a named `public style`, or a host element so its scope stays bounded. For app-wide resets, use `global_styles` in `dotwork.toml`.".to_string(),
                ),
                fix: None,
            });
        } else if trimmed.is_empty() {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Style,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.empty_global_style_target".to_string(),
                message: "Empty target in `style global \"\"`.".to_string(),
                hint: Some("Specify the descendant target to style, e.g. `style global \"blockquote\"`.".to_string()),
                fix: None,
            });
        } else if let Err(reason) = crate::ast::validate_global_style_target(trimmed) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Style,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.invalid_global_style_target".to_string(),
                message: format!("Invalid `style global \"{trimmed}\"`: {reason}."),
                hint: Some(
                    "Use a plain descendant selector (e.g. `h1, h2`, `blockquote`, `.cm-scroller`) without `{`, `}`, `;`, `@`, `<`, or unbalanced delimiters.".to_string(),
                ),
                fix: None,
            });
        } else if let Some(sch) = schema {
            let allowed = sch.allow_arbitrary_global_style_targets
                || sch.global_style_targets.iter().any(|t| t == trimmed);
            if !allowed {
                let hint = if sch.global_style_targets.is_empty() {
                    format!("Target `{current_target}` does not support `style global`. Use plain `style {{ ... }}` inside a `slot` for portable ambient styling.")
                } else {
                    format!(
                        "Valid `style global` targets for `{current_target}`: {}.",
                        sch.global_style_targets.join(", ")
                    )
                };
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Target,
                    file: file.to_string(),
                    line: style.span.line,
                    col: style.span.col,
                    code: "pc.unsupported_global_style_target".to_string(),
                    message: format!(
                        "`style global \"{trimmed}\"` is not supported on `target {current_target}`."
                    ),
                    hint: Some(hint),
                    fix: None,
                });
            }
        }
    }
    if let Some(ref pseudo) = style.pseudo {
        if current_target != "html" {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Target,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.unsupported_style_pseudo".to_string(),
                message: format!(
                    "CSS pseudo selector `style \"{pseudo}\"` is only supported on `target html` (found on `{current_target}`)."
                ),
                hint: Some("Remove the CSS pseudo selector or move this style to a `target html` file.".to_string()),
                fix: None,
            });
        } else if let Err((msg, hint)) = validate_style_pseudo(pseudo) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Style,
                file: file.to_string(),
                line: style.span.line,
                col: style.span.col,
                code: "pc.invalid_style_pseudo".to_string(),
                message: msg,
                hint,
                fix: None,
            });
        }
    }
    for and_group in &style.variant_combos {
        for v in and_group {
            let vpath = RefPath {
                segments: v.split('.').map(str::to_string).collect(),
            };
            if vpath.segments.len() >= 2 {
                used_imports.insert(vpath.segments[0].clone());
            }
            let is_doc_variant = graph.resolve_doc_variant(file, &vpath).is_some();
            let is_trigger = graph.resolve_trigger(file, &vpath).is_some();
            let is_builtin =
                is_portable_trigger_name(v) || is_lifecycle_variant_name(v);
            if !is_doc_variant
                && !is_trigger
                && !is_builtin
                && !declared_variants.is_empty()
                && !declared_variants.contains(v)
            {
                let mut available: Vec<String> = declared_variants.iter().cloned().collect();
                available.extend(graph.available_doc_variants(file, None));
                let dym = did_you_mean_suffix(v, &available);
                let hint = format!(
                    "Available variants: {}. Or declare `variant {v}` on the component.",
                    format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
                );
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    altitude: DiagnosticAltitude::Style,
                    file: file.to_string(),
                    line: style.span.line,
                    col: style.span.col,
                    code: "pc.unknown_variant".to_string(),
                    message: format!("Style references undeclared variant `{v}`.{dym}"),
                    hint: Some(hint),
                    fix: None,
                });
            }
        }
    }
    for ext in &style.extends {
        if let Some(first) = ext.segments.first() {
            used_imports.insert(first.clone());
        }
        match graph.resolve_style_mixin(file, ext) {
            None => {
                diags.push(build_unknown_style_mixin_diag(graph, file, ext, style.span));
            }
            Some((owner_file, _)) => {
                if let Some(owner_doc) = graph.documents.get(&owner_file) {
                    let owner_target = owner_doc.effective_target();
                    if owner_target != "any" && owner_target != current_target {
                        diags.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            altitude: DiagnosticAltitude::Target,
                            file: file.to_string(),
                            line: style.span.line,
                            col: style.span.col,
                            code: "pc.cross_target_style".to_string(),
                            message: format!(
                                "Cannot extend style `{}` from target `{owner_target}` inside target `{current_target}`.",
                                ext.display()
                            ),
                            hint: Some(format!(
                                "Style mixins are engine-specific and must come from a `{current_target}` file."
                            )),
                            fix: None,
                        });
                    }
                }
            }
        }
    }
    for decl in &style.declarations {
        validate_expr_refs(
            graph,
            file,
            &decl.value,
            decl.span,
            known_prefixes,
            used_imports,
            diags,
        );
    }
    for nested in &style.nested_styles {
        // Strict 1-level nesting invariant for clean Studio Inspector state-bar parity:
        // nested `style variant ...` / `style "::..."` / `style global "..."` are only allowed
        // inside named top-level styles (`public style cardBase { ... }`), never inside anonymous
        // element/slot `style { ... }` blocks or >1 level deep.
        if style.name.is_none() {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Syntax,
                file: file.to_string(),
                line: nested.span.line,
                col: nested.span.col,
                code: "pc.nested_style_only_in_named_style".to_string(),
                message: "Nested `style` blocks are only allowed inside named styles (e.g. `public style cardBase { ... }`).".to_string(),
                hint: Some(
                    "Place `style variant ...`, `style \"::...\"`, or `style global \"...\"` as a sibling block directly inside the element or `slot`.".to_string(),
                ),
                fix: None,
            });
            continue;
        }
        if !nested.nested_styles.is_empty() {
            for deep in &nested.nested_styles {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    altitude: DiagnosticAltitude::Syntax,
                    file: file.to_string(),
                    line: deep.span.line,
                    col: deep.span.col,
                    code: "pc.nested_style_max_depth".to_string(),
                    message: "Styles may only be nested one level deep inside a named style.".to_string(),
                    hint: Some(
                        "Combine modifiers on one line (e.g. `style variant hover \"::before\" { ... }`) so each state maps cleanly to a single Studio Inspector tab.".to_string(),
                    ),
                    fix: None,
                });
            }
        }
        validate_style_block(
            graph,
            file,
            current_target,
            schema,
            false,
            nested,
            declared_variants,
            known_prefixes,
            used_imports,
            diags,
        );
    }
}

fn validate_mode_arg(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    span: Span,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let items: Vec<&Expr> = match expr {
        Expr::List(list) => list.iter().collect(),
        single => vec![single],
    };
    for item in &items {
        if let Expr::Reference(path) | Expr::Var(path) = item {
            if let Some(first) = path.segments.first() {
                if known_prefixes.contains(first) {
                    used_imports.insert(first.clone());
                }
            }
        }
    }
    for res in graph.resolve_mode_arg(file, expr) {
        if let Err(bad) = res {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: span.line,
                col: span.col,
                code: "pc.unknown_mode".to_string(),
                message: format!("Unknown mode variant `{bad}` in `mode:`."),
                hint: Some(
                    "Reference a declared `public variant` (e.g. `mode: t.block` or `mode: [t.dark, t.block]`)."
                        .to_string(),
                ),
                fix: None,
            });
        }
    }
}

fn validate_expr_refs(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    span: Span,
    known_prefixes: &BTreeSet<String>,
    used_imports: &mut BTreeSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Var(path) => {
            if let Some(first) = path.segments.first() {
                used_imports.insert(first.clone());
            }
            if graph.resolve_token(file, path).is_none() {
                diags.push(build_unknown_token_diag(graph, file, path, true, None, span));
            }
        }
        Expr::Reference(path) => {
            if path.segments.len() >= 2 {
                let prefix = &path.segments[0];
                if known_prefixes.contains(prefix) {
                    used_imports.insert(prefix.clone());
                    if graph.resolve_token(file, path).is_none()
                        && graph.resolve_style_mixin(file, path).is_none()
                        && graph.resolve_trigger(file, path).is_none()
                        && graph.resolve_transition(file, path).is_none()
                    {
                        diags.push(build_unknown_token_diag(graph, file, path, false, None, span));
                    }
                }
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                validate_expr_refs(graph, file, item, span, known_prefixes, used_imports, diags);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                validate_expr_refs(graph, file, v, span, known_prefixes, used_imports, diags);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                validate_expr_refs(graph, file, &a.value, span, known_prefixes, used_imports, diags);
            }
        }
        Expr::Raw(raw) => {
            crate::raw_expr::visit_raw_var_refs(raw, &mut |target| {
                if let Some(path) = crate::raw_expr::parse_raw_ref_path(target) {
                    if let Some(first) = path.segments.first() {
                        used_imports.insert(first.clone());
                    }
                    if graph.resolve_token(file, &path).is_none() {
                        diags.push(build_unknown_token_diag(graph, file, &path, true, None, span));
                    }
                }
            });
        }
        _ => {}
    }
}

fn build_unknown_token_diag(
    graph: &PcGraph,
    file: &str,
    path: &RefPath,
    is_var_syntax: bool,
    custom_prefix: Option<&str>,
    span: Span,
) -> Diagnostic {
    let display = path.display();
    let ref_label = if is_var_syntax {
        format!("var({display})")
    } else {
        display.clone()
    };
    let head = custom_prefix.unwrap_or("Unresolved token");

    if path.segments.len() >= 2 && !graph.has_namespace_or_import(file, &path.segments[0]) {
        let bad_alias = &path.segments[0];
        let mut ns_candidates = graph.imported_aliases(file);
        ns_candidates.extend(graph.local_namespaces(file));
        let best_ns = suggest_closest(bad_alias, ns_candidates.iter().map(String::as_str))
            .map(str::to_string);
        let mut fix_edit: Option<TextEdit> = None;
        let suffix = if let Some(ref alias) = best_ns {
            let mut candidate_segs = vec![alias.clone()];
            candidate_segs.extend_from_slice(&path.segments[1..]);
            let rewritten = RefPath {
                segments: candidate_segs,
            };
            if graph.resolve_token(file, &rewritten).is_some() {
                let suggested = if is_var_syntax {
                    format!("var({})", rewritten.display())
                } else {
                    rewritten.display()
                };
                fix_edit = Some(TextEdit {
                    start_byte: span.start,
                    end_byte: span.end,
                    target_text: Some(ref_label.clone()),
                    replacement: suggested.clone(),
                });
                format!(" Did you mean `{suggested}`?")
            } else {
                format!(" Did you mean import alias `{alias}`?")
            }
        } else {
            let (best_tok, _) = graph.suggest_token(file, path);
            best_tok
                .map(|b| {
                    let suggested = if is_var_syntax {
                        format!("var({b})")
                    } else {
                        b
                    };
                    fix_edit = Some(TextEdit {
                        start_byte: span.start,
                        end_byte: span.end,
                        target_text: Some(ref_label.clone()),
                        replacement: suggested.clone(),
                    });
                    format!(" Did you mean `{suggested}`?")
                })
                .unwrap_or_default()
        };

        let aliases = graph.imported_aliases(file);
        let hint = if aliases.is_empty() {
            let all_toks = graph.available_tokens(file, None);
            if all_toks.is_empty() {
                format!(
                    "Import alias `{bad_alias}` is not declared. Add `import \"./tokens.pc\" as {bad_alias}` or declare a local `token`."
                )
            } else {
                format!(
                    "No imports declared. Available local tokens: {}.",
                    format_available_list(&all_toks, MAX_SUGGESTION_CANDIDATES)
                )
            }
        } else {
            format!(
                "Imported aliases: {}.",
                format_available_list(&aliases, MAX_SUGGESTION_CANDIDATES)
            )
        };
        return Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_token".to_string(),
            message: format!(
                "{head} `{ref_label}`: unknown import alias `{bad_alias}`.{suffix}"
            ),
            hint: Some(hint),
            fix: fix_edit,
        };
    }

    if graph.has_private_token(file, path) {
        let alias = &path.segments[0];
        let tok_name = path.segments[1..].join(".");
        return Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_token".to_string(),
            message: format!(
                "{head} `{ref_label}`: token `{tok_name}` exists in `{alias}` but is not marked `public`."
            ),
            hint: Some(format!("Mark `public token {tok_name}` in `{alias}` to export it.")),
            fix: None,
        };
    }

    let (best, available) = graph.suggest_token(file, path);
    let mut fix_edit: Option<TextEdit> = None;
    let dym = best
        .as_deref()
        .map(|b| {
            let suggested = if is_var_syntax {
                format!("var({b})")
            } else {
                b.to_string()
            };
            fix_edit = Some(TextEdit {
                start_byte: span.start,
                end_byte: span.end,
                target_text: Some(ref_label.clone()),
                replacement: suggested.clone(),
            });
            format!(" Did you mean `{suggested}`?")
        })
        .unwrap_or_default();
    let hint = if available.is_empty() {
        "Check the token name/namespace and ensure imported tokens are `public`.".to_string()
    } else if path.segments.len() >= 2 && graph.has_namespace_or_import(file, &path.segments[0]) {
        format!(
            "Available tokens in `{}`: {}.",
            path.segments[0],
            format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
        )
    } else {
        format!(
            "Available tokens: {}.",
            format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
        )
    };
    Diagnostic {
        severity: DiagnosticSeverity::Error,
        altitude: DiagnosticAltitude::Graph,
        file: file.to_string(),
        line: span.line,
        col: span.col,
        code: "pc.unknown_token".to_string(),
        message: format!("{head} `{ref_label}`.{dym}"),
        hint: Some(hint),
        fix: fix_edit,
    }
}

fn build_unknown_style_mixin_diag(
    graph: &PcGraph,
    file: &str,
    ext: &RefPath,
    span: Span,
) -> Diagnostic {
    let display = ext.display();
    if ext.segments.len() >= 2 && !graph.has_namespace_or_import(file, &ext.segments[0]) {
        let bad_alias = &ext.segments[0];
        let mut ns_candidates = graph.imported_aliases(file);
        ns_candidates.extend(graph.local_namespaces(file));
        let best_ns = suggest_closest(bad_alias, ns_candidates.iter().map(String::as_str))
            .map(str::to_string);
        let mut fix_edit: Option<TextEdit> = None;
        let dym = if let Some(ref alias) = best_ns {
            let mut segs = vec![alias.clone()];
            segs.extend_from_slice(&ext.segments[1..]);
            let rewritten = RefPath { segments: segs };
            if graph.resolve_style_mixin(file, &rewritten).is_some() {
                let suggested = rewritten.display();
                fix_edit = Some(TextEdit {
                    start_byte: span.start,
                    end_byte: span.end,
                    target_text: Some(display.clone()),
                    replacement: suggested.clone(),
                });
                format!(" Did you mean `{suggested}`?")
            } else {
                format!(" Did you mean import alias `{alias}`?")
            }
        } else {
            String::new()
        };
        let aliases = graph.imported_aliases(file);
        let available = graph.available_style_mixins(file, None);
        let mut hint_parts = Vec::new();
        if !aliases.is_empty() {
            hint_parts.push(format!(
                "Imported aliases: {}",
                format_available_list(&aliases, MAX_SUGGESTION_CANDIDATES)
            ));
        }
        if !available.is_empty() {
            hint_parts.push(format!(
                "Available style mixins: {}",
                format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
            ));
        }
        let hint = if hint_parts.is_empty() {
            "Import the style library or declare a local named `style` mixin.".to_string()
        } else {
            format!("{}.", hint_parts.join(". "))
        };
        return Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_style_mixin".to_string(),
            message: format!(
                "Cannot resolve `style extends {display}`: unknown import alias `{bad_alias}`.{dym}"
            ),
            hint: Some(hint),
            fix: fix_edit,
        };
    }

    if graph.has_private_style_mixin(file, ext) {
        let alias = &ext.segments[0];
        let name = ext.segments[1..].join(".");
        return Diagnostic {
            severity: DiagnosticSeverity::Error,
            altitude: DiagnosticAltitude::Graph,
            file: file.to_string(),
            line: span.line,
            col: span.col,
            code: "pc.unknown_style_mixin".to_string(),
            message: format!(
                "Cannot resolve `style extends {display}`: style `{name}` exists in `{alias}` but is not marked `public`."
            ),
            hint: Some(format!("Mark `public style {name}` in `{alias}` to export it.")),
            fix: None,
        };
    }

    let (best, available) = graph.suggest_style_mixin(file, ext);
    let mut fix_edit: Option<TextEdit> = None;
    let dym = best
        .as_deref()
        .map(|b| {
            fix_edit = Some(TextEdit {
                start_byte: span.start,
                end_byte: span.end,
                target_text: Some(display.clone()),
                replacement: b.to_string(),
            });
            format!(" Did you mean `{b}`?")
        })
        .unwrap_or_default();
    let hint = if available.is_empty() {
        "Make sure the mixin exists and is marked `public` if imported.".to_string()
    } else {
        format!(
            "Available style mixins: {}.",
            format_available_list(&available, MAX_SUGGESTION_CANDIDATES)
        )
    };
    Diagnostic {
        severity: DiagnosticSeverity::Error,
        altitude: DiagnosticAltitude::Graph,
        file: file.to_string(),
        line: span.line,
        col: span.col,
        code: "pc.unknown_style_mixin".to_string(),
        message: format!("Cannot resolve `style extends {display}`.{dym}"),
        hint: Some(hint),
        fix: fix_edit,
    }
}

fn validate_component_instance_args(
    file: &str,
    el: &ElementNode,
    target_comp: &ComponentDecl,
    schema: &TargetSchema,
    diags: &mut Vec<Diagnostic>,
) {
    let mut allowed = BTreeSet::new();
    let mut prop_names = BTreeSet::new();
    let mut bool_variants = BTreeSet::new();
    let mut declared_candidates = Vec::new();
    let mut exclusive_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for common in COMMON_INSTANCE_ARGS {
        allowed.insert((*common).to_string());
    }
    for extra in &schema.instance_args {
        allowed.insert(extra.clone());
    }
    for (ns, p) in target_comp.all_props() {
        allowed.insert(p.name.clone());
        prop_names.insert(p.name.clone());
        declared_candidates.push(p.name.clone());
        if let Some(ns_name) = ns {
            let qualified = format!("{ns_name}.{}", p.name);
            allowed.insert(qualified.clone());
            prop_names.insert(qualified.clone());
            declared_candidates.push(qualified);
        }
        if let Some(bind) = p.constraint("bind").and_then(Expr::as_str_like) {
            allowed.insert(bind.to_string());
            prop_names.insert(bind.to_string());
        }
    }
    for v in &target_comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                allowed.insert(name.clone());
                bool_variants.insert(name.clone());
                declared_candidates.push(name.clone());
            }
            VariantKind::Exclusive { group, states, .. } => {
                allowed.insert(group.clone());
                declared_candidates.push(group.clone());
                exclusive_groups.insert(group.clone(), states.clone());
                for s in states {
                    allowed.insert(s.clone());
                    declared_candidates.push(s.clone());
                }
            }
        }
    }
    for (k, val_expr) in &el.args {
        if !allowed.contains(k) {
            let best = suggest_closest(k, declared_candidates.iter().map(String::as_str))
                .or_else(|| suggest_closest(k, schema.instance_args.iter().map(String::as_str)))
                .or_else(|| suggest_closest(k, COMMON_INSTANCE_ARGS.iter().copied()));
            let dym = best
                .map(|b| format!(" Did you mean `{b}`?"))
                .unwrap_or_default();
            let hint = if declared_candidates.is_empty() {
                format!(
                    "Component `{}` declares no props or variants.",
                    target_comp.name
                )
            } else {
                format!(
                    "Available props/variants on `{}`: {}.",
                    target_comp.name,
                    format_available_list(&declared_candidates, MAX_SUGGESTION_CANDIDATES)
                )
            };
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.unknown_prop".to_string(),
                message: format!(
                    "Component `{}` has no prop or variant named `{k}`.{dym}",
                    target_comp.name
                ),
                hint: Some(hint),
                fix: None,
            });
            continue;
        }
        // Boolean variants are state predicates pinned with `true` / `false`, not variable expressions.
        if bool_variants.contains(k) && !prop_names.contains(k) && !matches!(val_expr, Expr::Bool(_)) {
            diags.push(Diagnostic {
                severity: DiagnosticSeverity::Error,
                altitude: DiagnosticAltitude::Component,
                file: file.to_string(),
                line: el.span.line,
                col: el.span.col,
                code: "pc.invalid_variant_value".to_string(),
                message: format!(
                    "Variant `{k}` on `{}` expects a boolean literal (`true` or `false`), not an expression.",
                    target_comp.name
                ),
                hint: Some(
                    "Component variants are state predicates (pin with `true`/`false`). For shared cross-component modes, declare a `public variant` in an untargeted `theme.pc` file; for dynamic values, declare a `prop`."
                        .to_string(),
                ),
                fix: None,
            });
            continue;
        }
        // Validate exclusive variant group literal values (e.g. `BadgePill(tone: "bogus")`)
        if let Some(valid_states) = exclusive_groups.get(k) {
            let literal = match val_expr {
                Expr::Str(s) | Expr::Keyword(s) => Some(s.as_str()),
                _ => None,
            };
            if let Some(chosen) = literal {
                if !valid_states.iter().any(|s| s == chosen) {
                    let dym = did_you_mean_suffix(chosen, valid_states);
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        altitude: DiagnosticAltitude::Component,
                        file: file.to_string(),
                        line: el.span.line,
                        col: el.span.col,
                        code: "pc.invalid_variant_value".to_string(),
                        message: format!(
                            "Invalid value `{chosen}` for variant `{k}` on `{}`.{dym}",
                            target_comp.name
                        ),
                        hint: Some(format!("Valid values: {}", valid_states.join(" | "))),
                        fix: None,
                    });
                }
            }
        }
    }
}

/// Workspace-wide lint pass (`DiagnosticAltitude::Lint`):
/// - `pc.unused_token` (Warning): private token declared in a file that is never referenced
/// - `pc.unused_component` (Info): private component never instantiated anywhere in the graph
/// - `pc.hardcoded_token_match` (Info): literal spacing/color/radius matching an imported token
fn run_workspace_lints(graph: &PcGraph, diags: &mut Vec<Diagnostic>) {
    let mut used_tokens: BTreeSet<(String, String)> = BTreeSet::new();
    let mut used_components: BTreeSet<(String, String)> = BTreeSet::new();

    for (file, doc) in &graph.documents {
        for tok in &doc.tokens {
            collect_used_tokens_in_expr(graph, file, &tok.value, &mut used_tokens);
        }
        for st in &doc.styles {
            for decl in &st.declarations {
                collect_used_tokens_in_expr(graph, file, &decl.value, &mut used_tokens);
            }
        }
        for comp in &doc.components {
            for prop in &comp.props {
                if let Some(ref d) = prop.default {
                    collect_used_tokens_in_expr(graph, file, d, &mut used_tokens);
                }
            }
            if let Some(ref render) = comp.render {
                collect_usage_in_element(
                    graph,
                    file,
                    render,
                    &mut used_tokens,
                    &mut used_components,
                );
            }
        }
        for frame in &doc.frames {
            collect_usage_in_element(graph, file, frame, &mut used_tokens, &mut used_components);
        }
    }

    for (file, doc) in &graph.documents {
        // 1. Unused private tokens
        for tok in &doc.tokens {
            if !tok.is_public && !used_tokens.contains(&(file.clone(), tok.name.clone())) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    altitude: DiagnosticAltitude::Lint,
                    file: file.clone(),
                    line: tok.span.line,
                    col: tok.span.col,
                    code: "pc.unused_token".to_string(),
                    message: format!("Unused private token `{}`.", tok.name),
                    hint: Some("Remove it, reference it, or mark it `public` if exported.".to_string()),
                    fix: None,
                });
            }
        }

        // 2. Unused private components
        for comp in &doc.components {
            if !comp.is_public && !used_components.contains(&(file.clone(), comp.name.clone())) {
                diags.push(Diagnostic {
                    severity: DiagnosticSeverity::Info,
                    altitude: DiagnosticAltitude::Lint,
                    file: file.clone(),
                    line: comp.span.line,
                    col: comp.span.col,
                    code: "pc.unused_component".to_string(),
                    message: format!("Unused private component `{}`.", comp.name),
                    hint: Some("Remove it, instantiate it, or mark it `public`.".to_string()),
                    fix: None,
                });
            }
        }

        // 3. Hardcoded literal values matching imported design tokens
        let value_to_token = build_imported_token_lookup(graph, file, doc);
        if !value_to_token.is_empty() {
            for st in &doc.styles {
                lint_hardcoded_tokens_in_style(file, st, &value_to_token, diags);
            }
            for comp in &doc.components {
                if let Some(ref render) = comp.render {
                    lint_hardcoded_tokens_in_element(file, render, &value_to_token, diags);
                }
            }
            for frame in &doc.frames {
                lint_hardcoded_tokens_in_element(file, frame, &value_to_token, diags);
            }
        }
    }
}

fn collect_used_tokens_in_expr(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    used_tokens: &mut BTreeSet<(String, String)>,
) {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((owner_file, tok)) = graph.resolve_token(file, path) {
                used_tokens.insert((owner_file, tok.name.clone()));
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                collect_used_tokens_in_expr(graph, file, item, used_tokens);
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_used_tokens_in_expr(graph, file, v, used_tokens);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_used_tokens_in_expr(graph, file, &a.value, used_tokens);
            }
        }
        _ => {}
    }
}

fn collect_usage_in_element(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    used_tokens: &mut BTreeSet<(String, String)>,
    used_components: &mut BTreeSet<(String, String)>,
) {
    if let Some((owner_file, comp)) =
        graph.resolve_component(file, el.namespace.as_deref(), &el.tag)
    {
        used_components.insert((owner_file, comp.name.clone()));
    }
    for (_, v) in &el.args {
        collect_used_tokens_in_expr(graph, file, v, used_tokens);
    }
    for st in &el.styles {
        for decl in &st.declarations {
            collect_used_tokens_in_expr(graph, file, &decl.value, used_tokens);
        }
    }
    for ov in &el.overrides {
        for st in &ov.styles {
            for decl in &st.declarations {
                collect_used_tokens_in_expr(graph, file, &decl.value, used_tokens);
            }
        }
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => {
                collect_usage_in_element(graph, file, cel, used_tokens, used_components);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        collect_usage_in_element(graph, file, nel, used_tokens, used_components);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TokenCategory {
    Color,
    Spacing,
    Radius,
}

fn classify_token_name(name: &str) -> Option<(TokenCategory, u8)> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("space0") {
        return Some((TokenCategory::Spacing, 0)); // Prefer IBM Carbon space01..space09
    }
    if lower.starts_with("space") || lower.starts_with("gap") {
        return Some((TokenCategory::Spacing, 1));
    }
    if lower.starts_with("radius") {
        return Some((TokenCategory::Radius, 0));
    }
    Some((TokenCategory::Color, 0))
}

fn canonical_literal_key(expr: &Expr) -> Option<(TokenCategory, String)> {
    match expr {
        Expr::HexColor(h) => Some((TokenCategory::Color, h.to_ascii_lowercase())),
        Expr::Measurement { value, unit } if unit == "px" => {
            // Skip trivial 0px/1px hairlines
            if *value <= 1.0 {
                return None;
            }
            let formatted = crate::serialize::format_number(*value);
            Some((TokenCategory::Spacing, format!("{formatted}px")))
        }
        _ => None,
    }
}

fn build_imported_token_lookup(
    graph: &PcGraph,
    file: &str,
    doc: &Document,
) -> BTreeMap<(TokenCategory, String), (u8, String)> {
    let mut map: BTreeMap<(TokenCategory, String), (u8, String)> = BTreeMap::new();
    for imp in &doc.imports {
        let Some((_, imp_doc)) = graph.resolve_import_doc(file, &imp.namespace) else {
            continue;
        };
        for tok in &imp_doc.tokens {
            if !tok.is_public {
                continue;
            }
            let Some((raw_cat, val_key)) = canonical_literal_key(&tok.value) else {
                continue;
            };
            let Some((name_cat, prio)) = classify_token_name(&tok.name) else {
                continue;
            };
            let cat = match (raw_cat, name_cat) {
                (TokenCategory::Color, _) => TokenCategory::Color,
                (TokenCategory::Spacing, TokenCategory::Radius) => TokenCategory::Radius,
                (TokenCategory::Spacing, TokenCategory::Spacing) => TokenCategory::Spacing,
                _ => continue,
            };
            let qualified = format!("{}.{}", imp.namespace, tok.name);
            let key = (cat, val_key);
            let replace = match map.get(&key) {
                None => true,
                Some((existing_prio, _)) => prio < *existing_prio,
            };
            if replace {
                map.insert(key, (prio, qualified));
            }
        }
    }
    map
}

fn style_prop_token_category(prop: &str) -> Option<TokenCategory> {
    match prop {
        "color" | "background" | "backgroundColor" | "background-color" | "borderColor"
        | "border-color" => Some(TokenCategory::Color),
        "gap" | "rowGap" | "columnGap" | "padding" | "paddingTop" | "paddingRight"
        | "paddingBottom" | "paddingLeft" | "margin" | "marginTop" | "marginRight"
        | "marginBottom" | "marginLeft" => Some(TokenCategory::Spacing),
        "radius" | "borderRadius" | "border-radius" => Some(TokenCategory::Radius),
        _ => None,
    }
}

fn lint_hardcoded_tokens_in_style(
    file: &str,
    style: &StyleBlock,
    lookup: &BTreeMap<(TokenCategory, String), (u8, String)>,
    diags: &mut Vec<Diagnostic>,
) {
    for decl in &style.declarations {
        let Some(cat) = style_prop_token_category(&decl.name) else {
            continue;
        };
        check_hardcoded_expr(file, &decl.name, cat, &decl.value, decl.span, lookup, diags);
    }
}

fn check_hardcoded_expr(
    file: &str,
    prop_name: &str,
    cat: TokenCategory,
    expr: &Expr,
    span: Span,
    lookup: &BTreeMap<(TokenCategory, String), (u8, String)>,
    diags: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Map(entries) if cat == TokenCategory::Spacing => {
            for (_, v) in entries {
                check_hardcoded_expr(file, prop_name, cat, v, span, lookup, diags);
            }
        }
        _ => {
            if let Some((_, val_key)) = canonical_literal_key(expr) {
                if let Some((_, token_ref)) = lookup.get(&(cat, val_key.clone())) {
                    diags.push(Diagnostic {
                        severity: DiagnosticSeverity::Info,
                        altitude: DiagnosticAltitude::Lint,
                        file: file.to_string(),
                        line: span.line,
                        col: span.col,
                        code: "pc.hardcoded_token_match".to_string(),
                        message: format!(
                            "`{prop_name}: {val_key}` matches imported token `{token_ref}`."
                        ),
                        hint: Some(format!("Use `{token_ref}` instead of `{val_key}`.")),
                        fix: None,
                    });
                }
            }
        }
    }
}

fn lint_hardcoded_tokens_in_element(
    file: &str,
    el: &ElementNode,
    lookup: &BTreeMap<(TokenCategory, String), (u8, String)>,
    diags: &mut Vec<Diagnostic>,
) {
    for st in &el.styles {
        lint_hardcoded_tokens_in_style(file, st, lookup, diags);
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(cel) => lint_hardcoded_tokens_in_element(file, cel, lookup, diags),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(nel) = nested {
                        lint_hardcoded_tokens_in_element(file, nel, lookup, diags);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

#[cfg(test)]
mod lint_tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    #[test]
    fn workspace_lints_detect_unused_private_tokens_components_and_hardcoded_token_matches() {
        let tokens = r#"
public token surface = #121216
public token space05 = 16px
public token space2  = 8px
public token space03 = 8px
"#;
        let card = r#"
target html
import "./tokens.pc" as theme

token deadPrivate = #ff0000

component DeadHelper {
  render div { text "unused" }
}

public component Card {
  render div root {
    style {
      background: #121216
      padding: { x: 16px, y: 8px }
    }
    text "Hi"
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file("card.pc", card);
        let graph = PcGraph::load("card.pc", &loader).expect("load");
        let diags = validate_graph(&graph, &TargetSchemaRegistry::new());
        let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"pc.unused_token"), "missing pc.unused_token in {diags:?}");
        assert!(codes.contains(&"pc.unused_component"), "missing pc.unused_component in {diags:?}");
        let hardcoded: Vec<&Diagnostic> = diags
            .iter()
            .filter(|d| d.code == "pc.hardcoded_token_match")
            .collect();
        assert_eq!(hardcoded.len(), 3, "expected 3 hardcoded matches (#121216, 16px, 8px): {hardcoded:?}");
        // Must prefer IBM Carbon `theme.space03` over legacy `theme.space2` for 8px!
        assert!(
            hardcoded.iter().any(|d| d.message.contains("theme.space03")),
            "expected IBM Carbon space03 preference: {hardcoded:?}"
        );
    }

    #[test]
    fn deployment_capability_gate_enforces_script_host_poster_policy_and_registration() {
        let mut reg = TargetSchemaRegistry::new();
        reg.register(TargetSchema {
            id: "compose".into(),
            description: "Jetpack Compose".into(),
            runtime: TargetRuntimeKind::NativeUi,
            supports_child_mounts: true,
            ..Default::default()
        });
        reg.register(TargetSchema {
            id: "custom/particles".into(),
            description: "Scripted portable GPU scene".into(),
            runtime: TargetRuntimeKind::PortableGpu,
            fallback_chain: vec![RendererFallbackTier::StaticSvg],
            ..Default::default()
        });

        let mut android_caps = DeploymentCapabilities {
            ui_backend: "compose".into(),
            os: "android".into(),
            renderer: "gles3".into(),
            available_features: ["gles3".into()].into_iter().collect(),
            registered_targets: Some(["custom/particles".into()].into_iter().collect()),
            strict_export: true,
        };

        // 1. Decorative scripted portable-GPU scene on Android (missing js-script-host) degrades cleanly to poster
        let decorative_req = MountDeploymentRequirements {
            component_name: Some("AmbientBg".into()),
            required_features: ["gles3".into(), "js-script-host".into()].into_iter().collect(),
            requires_interaction: false,
            has_poster_asset: true,
        };
        assert!(matches!(
            reg.check_deployment_compatibility("compose", "custom/particles", &android_caps, &decorative_req),
            DeploymentCompatibilityOutcome::DegradedFallback { ref fallback, .. } if fallback == "poster"
        ));

        // 2. Interactive scripted mount CANNOT silently degrade to a static poster!
        let interactive_req = MountDeploymentRequirements {
            requires_interaction: true,
            ..decorative_req.clone()
        };
        assert!(matches!(
            reg.check_deployment_compatibility("compose", "custom/particles", &android_caps, &interactive_req),
            DeploymentCompatibilityOutcome::Incompatible(ref msg) if msg.contains("cannot degrade to a static `poster`")
        ));

        // 3. When host supplies `js-script-host` (or frame provider) AND registers the target, it is Compatible
        android_caps.available_features.insert("js-script-host".into());
        assert_eq!(
            reg.check_deployment_compatibility("compose", "custom/particles", &android_caps, &interactive_req),
            DeploymentCompatibilityOutcome::Compatible
        );

        // 4. Unregistered adapter warns in dev and fails closed at strict_export
        android_caps.registered_targets = Some(std::collections::BTreeSet::new());
        assert!(matches!(
            reg.check_deployment_compatibility("compose", "custom/particles", &android_caps, &interactive_req),
            DeploymentCompatibilityOutcome::Incompatible(ref msg) if msg.contains("no registered host adapter")
        ));
        android_caps.strict_export = false;
        assert!(matches!(
            reg.check_deployment_compatibility("compose", "custom/particles", &android_caps, &interactive_req),
            DeploymentCompatibilityOutcome::Warning(ref msg) if msg.contains("no registered host adapter")
        ));
    }
}
