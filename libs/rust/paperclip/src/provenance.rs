//! Target-agnostic computed property stacks, provenance layers, platform baseline contracts,
//! and environment context (`paperclip::provenance`).
//!
//! `paperclip` core stays 100% platform-agnostic (zero HTML, CSS, SwiftUI, Compose, or GPU
//! hardcoding). Each target adapter (`paperclip-html`, `paperclip-native`, `dotwork-paperclip`,
//! or custom `engines/*/schema.json`) supplies a compact [`TargetStyleModel`] declaring its own:
//! - Inheritable properties & channel name (`"CSS Cascade"`, `"SwiftUI Environment"`, `"CompositionLocal"`),
//! - Shorthand ↔ longhand sub-channel decomposition map,
//! - Environment-aware offline baseline defaults (e.g. iPhone HIG Dynamic Type, Material 3, HTML UA),
//! - Non-meaningful runtime default filter & pure layout no-op hints.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::schema::{TargetSchema, TargetSchemaRegistry};

/// System color scheme / appearance for evaluating environment-aware platform defaults & triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

/// Dynamic Type / system font-scale category (Apple Dynamic Type + Android `fontScale`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextScale {
    XSmall,
    Small,
    Medium,
    #[default]
    Default,
    Large,
    XLarge,
    XxLarge,
    XxxLarge,
    Ax1,
    Ax2,
    Ax3,
    Ax4,
    Ax5,
}

impl TextScale {
    /// Multiplier relative to `Default` (`1.0`), calibrated against Apple Dynamic Type Body curve
    /// and Android `fontScale`.
    pub fn multiplier(self) -> f64 {
        match self {
            Self::XSmall => 0.82,
            Self::Small => 0.88,
            Self::Medium => 0.94,
            Self::Default => 1.0,
            Self::Large => 1.06,
            Self::XLarge => 1.15,
            Self::XxLarge => 1.24,
            Self::XxxLarge => 1.35,
            Self::Ax1 => 1.65,
            Self::Ax2 => 1.94,
            Self::Ax3 => 2.35,
            Self::Ax4 => 2.76,
            Self::Ax5 => 3.12,
        }
    }

    pub fn parse_loose(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "xs" | "xsmall" | "extra-small" => Self::XSmall,
            "sm" | "small" => Self::Small,
            "md" | "medium" => Self::Medium,
            "default" | "normal" | "l" | "base" => Self::Default,
            "lg" | "large" => Self::Large,
            "xl" | "xlarge" | "extra-large" => Self::XLarge,
            "2xl" | "xxl" | "xxlarge" => Self::XxLarge,
            "3xl" | "xxxl" | "xxxlarge" => Self::XxxLarge,
            "ax1" | "accessibility1" => Self::Ax1,
            "ax2" | "accessibility2" => Self::Ax2,
            "ax3" | "accessibility3" => Self::Ax3,
            "ax4" | "accessibility4" => Self::Ax4,
            "ax5" | "accessibility5" => Self::Ax5,
            _ => Self::Default,
        }
    }
}

/// Accessibility contrast level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContrastLevel {
    #[default]
    Standard,
    Increased,
}

/// Layout writing direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutDir {
    #[default]
    Ltr,
    Rtl,
}

/// Target preview environment passed into `inspect_node_with_options` so platform baselines,
/// semantic colors, Dynamic Type / Material scales, and viewport triggers evaluate truthfully.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentContext {
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default)]
    pub text_scale: TextScale,
    #[serde(default)]
    pub contrast: ContrastLevel,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default)]
    pub reduced_transparency: bool,
    #[serde(default)]
    pub layout_direction: LayoutDir,
    /// Optional device/platform class (e.g. `"iphone"`, `"ipad"`, `"macos"`, `"android-phone"`, `"web"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_class: Option<String>,
    /// Optional `(width, height)` in logical units (auto-populated from enclosing `@frame` when unset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport_size: Option<(f64, f64)>,
    /// Optional theme seed color (e.g. Material 3 dynamic color seed or custom accent tint).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_seed: Option<String>,
}

/// Fidelity of a computed property layer value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueFidelity {
    /// Explicitly authored in `.pc` source (local, mixin, variant, component, override, token, prop).
    #[default]
    Authored,
    /// Synthesized from a declarative offline platform/engine baseline model (e.g. iOS HIG, M3, HTML UA).
    Baseline,
}

/// Whether a layer replaces prior layers for the same property or wraps/stacks visually outside them
/// (e.g. SwiftUI `.padding().background()` wrapping a component root's inner `.background()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerMode {
    #[default]
    Replace,
    Wrap,
}

/// Exact navigable origin of one layer in a [`PropertyStack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LayerOrigin {
    /// Platform/device/engine baseline default (e.g. iPhone HIG, Material 3, HTML UA, engine schema).
    PlatformDefault {
        platform: String,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<String>,
    },
    /// Inherited from an ancestor element via target-native propagation (CSS Cascade, SwiftUI
    /// Environment, Compose CompositionLocal, or explicit `inherit` bridging).
    AncestorInherited {
        channel: String,
        ancestor_virt_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ancestor_source_id: Option<String>,
        ancestor_file: String,
        ancestor_tag: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ancestor_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style_id: Option<String>,
    },
    /// Inherited ambient style from an enclosing `slot <name> { style { ... } }`.
    SlotAmbient {
        slot_name: String,
        slot_virt_id: String,
        slot_file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style_id: Option<String>,
    },
    /// Shared `style` / `public style` mixin applied via `style extends ...`.
    Mixin {
        mixin_path: String,
        file: String,
        style_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        variant_combo: Vec<String>,
    },
    /// Defining component's root styles inherited by a component instance.
    InheritedComponentStyle {
        component: String,
        file: String,
        style_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        variant_combo: Vec<String>,
    },
    /// Local base `style { ... }` declaration on this element.
    BaseStyle {
        file: String,
        style_id: String,
    },
    /// Local `style variant ... { ... }` declaration on this element.
    VariantStyle {
        file: String,
        combo: Vec<String>,
        style_id: String,
    },
    /// Multi-hop or direct `override <path> { ... }` authored at a calling component instance.
    Override {
        author_file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author_component: Option<String>,
        author_instance_virt_id: String,
        author_instance_source_id: String,
        original_path: Vec<String>,
        override_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        variant_combo: Vec<String>,
        caller_depth: usize,
    },
    /// Explicit element argument (`Tag(k: v)`).
    ElementArg {
        file: String,
        arg_name: String,
    },
    /// Component instance argument (`Comp(k: v)`).
    InstanceArg {
        file: String,
        arg_name: String,
    },
    /// Component `prop` default value.
    PropDefault {
        file: String,
        prop_name: String,
    },
}

impl LayerOrigin {
    /// Stable deduplication key for inherited ancestor rules (matching `legacy-paperclip`'s
    /// inherited rule deduplication so nested identical wrappers do not spam provenance).
    pub fn dedup_key(&self) -> Option<String> {
        match self {
            Self::AncestorInherited {
                ancestor_file,
                style_id,
                ancestor_source_id,
                ..
            } => Some(format!(
                "anc:{ancestor_file}:{}:{}",
                style_id.as_deref().unwrap_or(""),
                ancestor_source_id.as_deref().unwrap_or("")
            )),
            Self::SlotAmbient {
                slot_file,
                slot_name,
                style_id,
                ..
            } => Some(format!(
                "slot:{slot_file}:{slot_name}:{}",
                style_id.as_deref().unwrap_or("")
            )),
            _ => None,
        }
    }
}

/// Upstream causal link explaining *why* a layer fired (e.g., an outer override flipped a variant,
/// or a prop was forwarded through an ancestor call chain).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum OriginCause {
    /// A variant was activated by an external `override <path> { variant ... }` at a caller site.
    OverrideVariant {
        variant: String,
        author_file: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author_component: Option<String>,
        author_instance_virt_id: String,
        original_path: Vec<String>,
        override_id: String,
    },
    /// A variant or value was activated via a prop passed through one or more instance call sites.
    PropChain {
        prop_name: String,
        hops: Vec<PropHop>,
    },
    /// A value was bridged from an ancestor via an explicit CSS `inherit` keyword on this node.
    ExplicitInherit {
        from_layer_index: usize,
    },
    /// A token value was remapped by an enclosing `mode: ...` attribute on an ancestor or frame.
    ModeScope {
        mode: String,
        owner_virt_id: String,
    },
}

/// One hop in a forwarded component prop chain (`HomePage → Toolbar → Button`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropHop {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    pub instance_virt_id: String,
    pub arg_name: String,
}

/// Status of a layer inside a [`PropertyStack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LayerStatus {
    /// Currently winning (either the top active layer, or an active wrapped modifier layer).
    Active,
    /// Active in source, but overwritten by a higher-precedence layer at `by`.
    Shadowed { by: usize },
    /// Shorthand layer where one or more sub-channels were overwritten above it while other
    /// sub-channels still come from this layer.
    PartiallyShadowed { by_channels: Vec<String> },
    /// Bridged downward by an explicit `inherit` keyword (not shadowing the ancestor layer).
    BridgedInherit { source_layer: usize },
}

/// One active (or shadowed) assignment layer in a [`PropertyStack`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyLayer {
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_ref: Option<String>,
    pub origin: LayerOrigin,
    pub status: LayerStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default)]
    pub layer_mode: LayerMode,
    #[serde(default)]
    pub important: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caused_by: Option<OriginCause>,
    #[serde(default)]
    pub fidelity: ValueFidelity,
}

/// Why a dormant assignment is not currently active on this node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum InactiveReason {
    /// Variant combo is not currently active (`style variant dark + hover`).
    VariantOff { combos: Vec<Vec<String>> },
    /// Platform branch inside `select(swiftui: ..., html: ...)` targeting another platform.
    PlatformBranch { platform: String },
    /// Pseudo-state / pseudo-element block (`:hover`, `::placeholder`).
    Pseudo { pseudo: String },
    /// Token variant mode not currently active (`token variant dark`).
    ModeOff { mode: String },
}

/// A dormant assignment defined on this node (or its override chain) that is not currently visible.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InactiveAssignment {
    pub reason: InactiveReason,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_ref: Option<String>,
    pub origin: LayerOrigin,
}

/// Pure static hint when an authored property has no visual effect in the current layout context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IneffectiveHint {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_fix: Option<String>,
}

/// Complete ordered assignment history + dormant assignments for one property on an inspected node.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyStack {
    /// Ordered lowest-precedence → highest-precedence active/shadowed layers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<PropertyLayer>,
    /// Dormant assignments (inactive variants, triggers, pseudo-states, other-platform `select(...)`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inactive: Vec<InactiveAssignment>,
    /// When a shorthand and one or more longhands interact, maps each sub-channel to its winning layer index.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub partial_channels: BTreeMap<String, usize>,
    /// Optional pure layout no-op hint (e.g. `gap` on `display: block`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ineffective: Option<IneffectiveHint>,
}

impl PropertyStack {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.inactive.is_empty()
    }

    /// Return the index of the currently winning `Active` (or `BridgedInherit`) top layer.
    pub fn winning_layer_index(&self) -> Option<usize> {
        // Prefer the last `Active` or `BridgedInherit` layer.
        self.layers
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| {
                matches!(
                    l.status,
                    LayerStatus::Active
                        | LayerStatus::PartiallyShadowed { .. }
                        | LayerStatus::BridgedInherit { .. }
                )
            })
            .map(|(idx, _)| idx)
    }

    /// Return the winning layer, following `BridgedInherit` back to its bridged ancestor source value.
    pub fn effective_layer(&self) -> Option<&PropertyLayer> {
        let idx = self.winning_layer_index()?;
        let layer = self.layers.get(idx)?;
        if let LayerStatus::BridgedInherit { source_layer } = layer.status {
            return self.layers.get(source_layer).or(Some(layer));
        }
        Some(layer)
    }

    /// Push a new active layer onto this stack, updating shadowed statuses, `!important`
    /// precedence inversion, explicit `inherit` bridging, and inherited source deduplication.
    ///
    /// Returns the index of the pushed layer (or `None` if deduplicated).
    pub fn push_layer(&mut self, mut layer: PropertyLayer) -> Option<usize> {
        // 1. Deduplicate identical inherited ancestor/slot source blocks
        if let Some(key) = layer.origin.dedup_key() {
            if self
                .layers
                .iter()
                .any(|existing| existing.origin.dedup_key().as_deref() == Some(key.as_str()))
            {
                return None;
            }
        }

        // 2. Explicit CSS `inherit` keyword bridging (from `legacy-paperclip`):
        //    Does NOT shadow the ancestor layer — instead bridges the nearest ancestor layer through!
        let is_explicit_inherit = layer
            .raw_expr
            .as_deref()
            .or_else(|| layer.value.as_str())
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("inherit"));

        if is_explicit_inherit {
            let ancestor_idx = self
                .layers
                .iter()
                .enumerate()
                .rev()
                .find(|(_, l)| {
                    matches!(
                        l.origin,
                        LayerOrigin::AncestorInherited { .. }
                            | LayerOrigin::SlotAmbient { .. }
                            | LayerOrigin::PlatformDefault { .. }
                    )
                })
                .map(|(i, _)| i);

            if let Some(src_idx) = ancestor_idx {
                let src_val = self.layers[src_idx].value.clone();
                let new_idx = self.layers.len();
                // Mark any intervening non-ancestor active layers as shadowed by the explicit `inherit`
                for (i, existing) in self.layers.iter_mut().enumerate() {
                    if i != src_idx
                        && matches!(
                            existing.status,
                            LayerStatus::Active | LayerStatus::PartiallyShadowed { .. }
                        )
                    {
                        existing.status = LayerStatus::Shadowed { by: new_idx };
                    }
                }
                layer.value = src_val;
                layer.status = LayerStatus::BridgedInherit {
                    source_layer: src_idx,
                };
                layer.caused_by = Some(OriginCause::ExplicitInherit {
                    from_layer_index: src_idx,
                });
                self.layers.push(layer);
                return Some(new_idx);
            }
        }

        let new_idx = self.layers.len();

        // 3. Wrapped modifier mode (e.g. SwiftUI/Compose stacked `.background()`):
        //    Does not shadow prior layers; both layers remain visually active in order.
        if layer.layer_mode == LayerMode::Wrap {
            layer.status = LayerStatus::Active;
            self.layers.push(layer);
            return Some(new_idx);
        }

        // 4. `!important` precedence inversion (from `legacy-paperclip`):
        //    If an existing active layer has `important: true` and the incoming layer does NOT,
        //    the incoming layer is immediately shadowed by the `!important` layer!
        let blocking_important = if !layer.important {
            self.layers
                .iter()
                .enumerate()
                .rev()
                .find(|(_, existing)| {
                    existing.important
                        && existing.channel == layer.channel
                        && matches!(
                            existing.status,
                            LayerStatus::Active | LayerStatus::PartiallyShadowed { .. }
                        )
                })
                .map(|(i, _)| i)
        } else {
            None
        };

        if let Some(imp_idx) = blocking_important {
            layer.status = LayerStatus::Shadowed { by: imp_idx };
            self.layers.push(layer);
            return Some(new_idx);
        }

        // 5. Standard precedence: shadow prior active layers on the same channel (or all layers
        //    when pushing a full property / shorthand reset).
        let incoming_channel = layer.channel.clone();
        for existing in &mut self.layers {
            if existing.layer_mode == LayerMode::Wrap {
                continue;
            }
            let same_scope = match (&incoming_channel, &existing.channel) {
                (None, _) => true,
                (Some(a), Some(b)) => a == b,
                (Some(_), None) => false, // handled via shorthand partial-channel update
            };
            if same_scope
                && matches!(
                    existing.status,
                    LayerStatus::Active
                        | LayerStatus::PartiallyShadowed { .. }
                        | LayerStatus::BridgedInherit { .. }
                )
            {
                existing.status = LayerStatus::Shadowed { by: new_idx };
            }
        }

        layer.status = LayerStatus::Active;
        self.layers.push(layer);
        Some(new_idx)
    }

    pub fn push_inactive(&mut self, item: InactiveAssignment) {
        if !self.inactive.contains(&item) {
            self.inactive.push(item);
        }
    }
}

/// Apply shorthand ↔ longhand sandwich reconciliation across `stacks` using `shorthand_map`.
///
/// Handles both directions cleanly:
/// - **Shorthand → Longhand:** `padding: 16px` followed by `padding-left: 8px` marks `padding`'s
///   shorthand layer `PartiallyShadowed { by_channels: ["padding-left"] }`, records
///   `partial_channels`, and keeps `padding-left`'s stack winning with `8px` above the shorthand!
/// - **Shorthand → Longhand → Shorthand:** A later `padding: 24px` shadows *both* the earlier
///   `padding: 16px` AND the intervening `padding-left: 8px`!
pub fn push_property_with_shorthands(
    stacks: &mut BTreeMap<String, PropertyStack>,
    prop_name: &str,
    layer: PropertyLayer,
    shorthand_map: &[(&str, &[&str])],
) {
    let norm = normalize_prop_key(prop_name);

    // Case 1: `norm` is a shorthand (e.g. `padding`, `margin`, `border`, `font`, `background`).
    if let Some((_, longhands)) = shorthand_map.iter().find(|(sh, _)| *sh == norm.as_str()) {
        let sh_stack = stacks.entry(norm.clone()).or_default();
        if let Some(sh_idx) = sh_stack.push_layer(layer.clone()) {
            // A full shorthand layer resets all sub-channels to itself (unless blocked by `!important`).
            if matches!(sh_stack.layers[sh_idx].status, LayerStatus::Active) {
                sh_stack.partial_channels.clear();
                for lh in *longhands {
                    sh_stack.partial_channels.insert((*lh).to_string(), sh_idx);
                }
            }
        }
        // Also propagate this shorthand layer into every longhand stack that already exists (or
        // will be overridden later), so `padding-left: 8px` followed by `padding: 24px` shadows
        // `padding-left` cleanly!
        for lh in *longhands {
            if let Some(lh_stack) = stacks.get_mut(*lh) {
                let mut delegated = layer.clone();
                delegated.channel = None;
                lh_stack.push_layer(delegated);
            }
        }
        return;
    }

    // Case 2: `norm` is a longhand belonging to one or more shorthands (e.g. `padding-left` -> `padding`).
    let parent_shorthands: Vec<(&str, &[&str])> = shorthand_map
        .iter()
        .copied()
        .filter(|(_, lhs)| lhs.contains(&norm.as_str()))
        .collect();

    // Seed the longhand stack with any active parent shorthand layer first so the longhand's
    // own provenance stack shows the shadowed shorthand underneath it!
    for (sh_name, _) in &parent_shorthands {
        let seed_layer = stacks
            .get(*sh_name)
            .and_then(|st| st.effective_layer())
            .filter(|l| !matches!(l.origin, LayerOrigin::PlatformDefault { .. }))
            .cloned();
        if let Some(seed) = seed_layer {
            let lh_stack = stacks.entry(norm.clone()).or_default();
            if lh_stack.layers.is_empty() {
                lh_stack.push_layer(seed);
            }
        }
    }

    // Push the longhand layer onto its own stack.
    let lh_stack = stacks.entry(norm.clone()).or_default();
    lh_stack.push_layer(layer.clone());

    // Record the sub-channel override on any parent shorthand stack that already has layers!
    for (sh_name, longhands) in parent_shorthands {
        if let Some(sh_stack) = stacks.get_mut(sh_name) {
            if sh_stack.layers.is_empty() {
                continue;
            }
            let prev_active = sh_stack.winning_layer_index();
            let mut ch_layer = layer.clone();
            ch_layer.channel = Some(norm.clone());
            if let Some(ch_idx) = sh_stack.push_layer(ch_layer) {
                if matches!(sh_stack.layers[ch_idx].status, LayerStatus::Active) {
                    // Populate untouched sibling channels from the shorthand winner if not set yet.
                    if let Some(p_idx) = prev_active {
                        if sh_stack.layers[p_idx].channel.is_none() {
                            for lh in longhands {
                                sh_stack
                                    .partial_channels
                                    .entry((*lh).to_string())
                                    .or_insert(p_idx);
                            }
                        }
                    }
                    sh_stack.partial_channels.insert(norm.clone(), ch_idx);
                    // Update any prior full shorthand layer to `PartiallyShadowed` (or fully
                    // `Shadowed` if every single sub-channel has now been overwritten!).
                    for (idx, existing) in sh_stack.layers.iter_mut().enumerate() {
                        if idx == ch_idx || existing.channel.is_some() {
                            continue;
                        }
                        if matches!(
                            existing.status,
                            LayerStatus::Active | LayerStatus::PartiallyShadowed { .. }
                        ) {
                            let overwritten: Vec<String> = longhands
                                .iter()
                                .filter(|lh| {
                                    sh_stack
                                        .partial_channels
                                        .get(**lh)
                                        .is_some_and(|winner| *winner != idx)
                                })
                                .map(|lh| (*lh).to_string())
                                .collect();
                            if overwritten.len() == longhands.len() && !longhands.is_empty() {
                                existing.status = LayerStatus::Shadowed { by: ch_idx };
                            } else if !overwritten.is_empty() {
                                existing.status = LayerStatus::PartiallyShadowed {
                                    by_channels: overwritten,
                                };
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Normalize property keys to canonical lowercase kebab-case (`fontSize` → `font-size`) so
/// camelCase and kebab-case declarations participate in the exact same stack and shorthand map.
pub fn normalize_prop_key(raw: &str) -> String {
    if raw.starts_with("--") {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        if ch.is_ascii_uppercase() {
            if !out.is_empty() {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// One offline platform/engine baseline property emitted by [`TargetStyleModel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineProp {
    pub name: String,
    pub value: Value,
    pub platform: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_expr: Option<String>,
}

/// Pluggable, target-owned style semantics contract (HTML, SwiftUI, Compose, GPU/Custom engines).
///
/// Lives in pure `paperclip`; implemented by external target crates so `paperclip` core never
/// hardcodes platform knowledge.
pub trait TargetStyleModel: Send + Sync {
    /// Target identifier matching `TargetSchema.id` (e.g. `"html"`, `"swiftui"`, `"compose"`).
    fn target_id(&self) -> &str;

    /// Human-readable inheritance channel label (e.g. `"CSS Cascade"`, `"SwiftUI Environment"`,
    /// `"CompositionLocal"`) and the list of inheritable property keys.
    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]);

    /// Whether custom variables (e.g. CSS `--*`) cascade automatically down ancestors.
    fn cascades_custom_vars(&self) -> bool {
        false
    }

    /// Shorthand → sub-channel decomposition map for partial-override tracking.
    fn shorthand_map(&self) -> &'static [(&'static str, &'static [&'static str])] {
        &[]
    }

    /// Resolve offline environment-aware baseline defaults for `(tag, args, env)`.
    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        args: &BTreeMap<String, Value>,
        env: &EnvironmentContext,
    ) -> Vec<BaselineProp>;

    /// True if a live runtime value for an unauthored property is a meaningless default zero
    /// (e.g. HTML `rgba(0, 0, 0, 0)` background on `<div>`).
    fn is_noop_runtime_default(&self, _tag: &str, _prop: &str, _value: &str) -> bool {
        false
    }

    /// Optional pure layout no-op diagnostics (e.g. `gap` on `display: block`).
    fn check_ineffective(
        &self,
        _prop: &str,
        _node_props: &BTreeMap<String, Value>,
        _parent_props: &BTreeMap<String, Value>,
    ) -> Option<IneffectiveHint> {
        None
    }

    /// Whether an instance-level style for `prop` stacks visually outside the defining component
    /// root (e.g. SwiftUI/Compose `.background()` / `.padding()` wrapper order).
    fn is_stacked_wrapper_prop(&self, _prop: &str) -> bool {
        false
    }
}

/// Automatic schema-driven [`TargetStyleModel`] for custom engines (`engines/*/schema.json`,
/// `dotwork/skin`, `dotwork/brushwork`) that derives baseline defaults directly from `TargetSchema`.
#[derive(Debug, Clone)]
pub struct SchemaStyleModel {
    schema: TargetSchema,
}

impl SchemaStyleModel {
    pub fn new(schema: TargetSchema) -> Self {
        Self { schema }
    }
}

impl TargetStyleModel for SchemaStyleModel {
    fn target_id(&self) -> &str {
        &self.schema.id
    }

    fn inheritable_properties(&self) -> (&'static str, &'static [&'static str]) {
        ("Engine Scope", &[])
    }

    fn resolve_baseline_defaults(
        &self,
        tag: &str,
        _args: &BTreeMap<String, Value>,
        _env: &EnvironmentContext,
    ) -> Vec<BaselineProp> {
        let Some(el) = self.schema.elements.iter().find(|e| e.tag == tag) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for arg in &el.args {
            if let Some(ref def) = arg.default {
                out.push(BaselineProp {
                    name: normalize_prop_key(&arg.name),
                    value: def.clone(),
                    platform: self.schema.id.clone(),
                    label: format!("{} Default ({tag})", self.schema.label),
                    raw_expr: None,
                });
            }
        }
        out
    }
}

/// Registry of target-owned [`TargetStyleModel`]s keyed by target ID.
#[derive(Clone, Default)]
pub struct StyleModelRegistry {
    models: BTreeMap<String, Arc<dyn TargetStyleModel>>,
}

impl StyleModelRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, model: Arc<dyn TargetStyleModel>) {
        self.models.insert(model.target_id().to_string(), model);
    }

    pub fn get(&self, target_id: &str) -> Option<&Arc<dyn TargetStyleModel>> {
        self.models.get(target_id)
    }

    /// Resolve the style model for `target_id`, falling back to a schema-derived [`SchemaStyleModel`]
    /// when `schemas` knows about `target_id` (giving every custom `engines/*` automatic baselines).
    pub fn resolve(
        &self,
        target_id: &str,
        schemas: Option<&TargetSchemaRegistry>,
    ) -> Option<Arc<dyn TargetStyleModel>> {
        if let Some(m) = self.models.get(target_id) {
            return Some(Arc::clone(m));
        }
        schemas
            .and_then(|reg| reg.get(target_id))
            .map(|schema| Arc::new(SchemaStyleModel::new(schema.clone())) as Arc<dyn TargetStyleModel>)
    }

    pub fn target_ids(&self) -> BTreeSet<String> {
        self.models.keys().cloned().collect()
    }
}

/// Parse an optional trailing `!important` suffix on a raw CSS value string.
pub fn split_important_value(raw: &str) -> (&str, bool) {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed
        .strip_suffix("!important")
        .or_else(|| trimmed.strip_suffix("!IMPORTANT"))
    {
        (stripped.trim_end(), true)
    } else {
        (trimmed, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mk_layer(val: &str, origin: LayerOrigin, important: bool) -> PropertyLayer {
        PropertyLayer {
            value: json!(val),
            raw_expr: Some(val.to_string()),
            token_ref: None,
            token_mode: None,
            prop_ref: None,
            origin,
            status: LayerStatus::Active,
            channel: None,
            layer_mode: LayerMode::Replace,
            important,
            caused_by: None,
            fidelity: ValueFidelity::Authored,
        }
    }

    #[test]
    fn shorthand_longhand_shorthand_sandwich_preserves_exact_channels() {
        let map: &[(&str, &[&str])] = &[(
            "padding",
            &[
                "padding-top",
                "padding-right",
                "padding-bottom",
                "padding-left",
            ],
        )];
        let mut stacks = BTreeMap::new();

        // Layer 0: Mixin `padding: 16px`
        push_property_with_shorthands(
            &mut stacks,
            "padding",
            mk_layer(
                "16px",
                LayerOrigin::Mixin {
                    mixin_path: "cardPad".into(),
                    file: "tokens.pc".into(),
                    style_id: "m1".into(),
                    variant_combo: vec![],
                },
                false,
            ),
            map,
        );

        // Layer 1: Local `padding-left: 8px` -> partially shadows `padding`!
        push_property_with_shorthands(
            &mut stacks,
            "padding-left",
            mk_layer(
                "8px",
                LayerOrigin::BaseStyle {
                    file: "card.pc".into(),
                    style_id: "s1".into(),
                },
                false,
            ),
            map,
        );

        let pad = &stacks["padding"];
        assert_eq!(
            pad.layers[0].status,
            LayerStatus::PartiallyShadowed {
                by_channels: vec!["padding-left".to_string()]
            }
        );
        assert_eq!(pad.partial_channels["padding-left"], 1);
        assert_eq!(pad.partial_channels["padding-top"], 0);
        assert_eq!(
            stacks["padding-left"].effective_layer().unwrap().value,
            json!("8px")
        );

        // Layer 2: Outer Override `padding: 24px` -> shadows BOTH Layer 0 and Layer 1!
        push_property_with_shorthands(
            &mut stacks,
            "padding",
            mk_layer(
                "24px",
                LayerOrigin::Override {
                    author_file: "page.pc".into(),
                    author_component: Some("Page".into()),
                    author_instance_virt_id: "i1".into(),
                    author_instance_source_id: "i1".into(),
                    original_path: vec!["card".into()],
                    override_id: "ov1".into(),
                    variant_combo: vec![],
                    caller_depth: 0,
                },
                false,
            ),
            map,
        );

        let pad = &stacks["padding"];
        assert_eq!(pad.layers[0].status, LayerStatus::Shadowed { by: 2 });
        assert_eq!(pad.layers[1].status, LayerStatus::Shadowed { by: 2 });
        assert_eq!(pad.layers[2].status, LayerStatus::Active);
        assert_eq!(
            stacks["padding-left"].effective_layer().unwrap().value,
            json!("24px")
        );
    }

    #[test]
    fn explicit_inherit_bridges_ancestor_value_without_shadowing() {
        let mut stack = PropertyStack::default();
        stack.push_layer(mk_layer(
            "12px",
            LayerOrigin::AncestorInherited {
                channel: "CSS Cascade".into(),
                ancestor_virt_id: "p1".into(),
                ancestor_source_id: Some("p1".into()),
                ancestor_file: "page.pc".into(),
                ancestor_tag: "div".into(),
                ancestor_name: Some("card".into()),
                style_id: Some("s0".into()),
            },
            false,
        ));
        stack.push_layer(mk_layer(
            "inherit",
            LayerOrigin::BaseStyle {
                file: "page.pc".into(),
                style_id: "s1".into(),
            },
            false,
        ));

        assert_eq!(stack.layers[0].status, LayerStatus::Active);
        assert_eq!(
            stack.layers[1].status,
            LayerStatus::BridgedInherit { source_layer: 0 }
        );
        assert_eq!(stack.effective_layer().unwrap().value, json!("12px"));
    }

    #[test]
    fn important_inverts_shadowing_until_higher_important_wins() {
        let mut stack = PropertyStack::default();
        stack.push_layer(mk_layer(
            "blue",
            LayerOrigin::BaseStyle {
                file: "a.pc".into(),
                style_id: "s0".into(),
            },
            true,
        ));
        stack.push_layer(mk_layer(
            "red",
            LayerOrigin::Override {
                author_file: "b.pc".into(),
                author_component: None,
                author_instance_virt_id: "i1".into(),
                author_instance_source_id: "i1".into(),
                original_path: vec!["x".into()],
                override_id: "o1".into(),
                variant_combo: vec![],
                caller_depth: 0,
            },
            false,
        ));
        assert_eq!(stack.layers[0].status, LayerStatus::Active);
        assert_eq!(stack.layers[1].status, LayerStatus::Shadowed { by: 0 });
        assert_eq!(stack.effective_layer().unwrap().value, json!("blue"));

        // A later `!important` overrides the earlier `!important`!
        stack.push_layer(mk_layer(
            "green",
            LayerOrigin::Override {
                author_file: "c.pc".into(),
                author_component: None,
                author_instance_virt_id: "i2".into(),
                author_instance_source_id: "i2".into(),
                original_path: vec!["x".into()],
                override_id: "o2".into(),
                variant_combo: vec![],
                caller_depth: 1,
            },
            true,
        ));
        assert_eq!(stack.layers[0].status, LayerStatus::Shadowed { by: 2 });
        assert_eq!(stack.layers[2].status, LayerStatus::Active);
        assert_eq!(stack.effective_layer().unwrap().value, json!("green"));
    }
}
