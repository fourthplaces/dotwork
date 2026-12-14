//! Granular, target-agnostic, algebraically invertible AST mutations keyed by canonical
//! hierarchical field paths so collaborative human/AI sessions, MCP tools, and Designer UI edits
//! reconcile cleanly, auto-merge disjoint paths, and support per-actor Undo without clobbering
//! peer work.

use serde::{Deserialize, Serialize};

use crate::ast::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MovePosition {
    Before,
    Inside,
    After,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum MutationOp {
    /// Update a component's `prop` default value (by component name + prop name).
    SetPropDefault {
        component: String,
        prop: String,
        value: Expr,
    },
    /// Patch a nested field inside a structured `prop` default record (e.g. `border.width` or
    /// `layout.gap`) without clobbering sibling fields or token references.
    SetPropDefaultSubKey {
        component: String,
        prop: String,
        path: Vec<String>,
        value: Expr,
    },
    /// Clear a component's `prop` default value (exact inverse of inserting a new default).
    ClearPropDefault { component: String, prop: String },
    /// Set or insert a declaration inside an element's base or variant `style` block.
    SetElementStyleDecl {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
        value: Expr,
    },
    /// Patch a nested field inside a composite style declaration (e.g. `border.width`,
    /// `padding.x`, `shadow.1.blur`, `turn.angle`) without replacing sibling fields.
    SetElementStyleSubKey {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
        /// Path segments into nested [`Expr::Map`] keys or numeric [`Expr::List`] indices.
        path: Vec<String>,
        value: Expr,
    },
    /// Remove a nested key inside a composite style declaration (exact inverse of inserting a sub-key).
    RemoveElementStyleSubKey {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
        path: Vec<String>,
    },
    /// Swap an element's tag identifier in-place (e.g. `VStack` <-> `HStack` <-> `ZStack` or
    /// `Column` <-> `Row` <-> `Box`), preserving all children, styles, args, and overrides.
    /// Exact inverse is `SetElementTag` with the previous tag.
    SetElementTag {
        #[serde(alias = "elementId")]
        element_id: String,
        tag: String,
    },
    /// Set or insert a named argument on an element (`at`, `size`, `depth`, `kind`, `move`, etc.),
    /// optionally patching a nested sub-path inside a composite arg (e.g. `turn.angle`, `curve.loops`).
    SetElementArg {
        #[serde(alias = "elementId")]
        element_id: String,
        arg: String,
        #[serde(default, alias = "argPath", alias = "arg_path")]
        path: Vec<String>,
        value: Expr,
    },
    /// Remove a named argument (or nested sub-key within it) from an element.
    RemoveElementArg {
        #[serde(alias = "elementId")]
        element_id: String,
        arg: String,
        #[serde(default, alias = "argPath", alias = "arg_path")]
        path: Vec<String>,
    },
    /// Remove a declaration inside an element's base or variant `style` block.
    RemoveElementStyleDecl {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
    },
    /// Set or insert a style declaration inside an instance's `override <path> { style ... }` block,
    /// creating the `override` block if it does not yet exist.
    SetOverrideStyleDecl {
        #[serde(alias = "instanceId")]
        instance_id: String,
        path: Vec<String>,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
        value: Expr,
    },
    /// Remove a style declaration from an instance's `override <path>` block, pruning empty
    /// style blocks and empty `override` blocks cleanly.
    RemoveOverrideStyleDecl {
        #[serde(alias = "instanceId")]
        instance_id: String,
        path: Vec<String>,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
    },
    /// Set or insert an attribute inside an instance's `override <path>` block.
    SetOverrideAttr {
        #[serde(alias = "instanceId")]
        instance_id: String,
        path: Vec<String>,
        attr: String,
        value: Expr,
    },
    /// Remove an attribute from an instance's `override <path>` block, pruning if empty.
    RemoveOverrideAttr {
        #[serde(alias = "instanceId")]
        instance_id: String,
        path: Vec<String>,
        attr: String,
    },
    /// Replace the active variant list inside an instance's `override <path>` block,
    /// pruning the `override` block if empty.
    SetOverrideVariants {
        #[serde(alias = "instanceId")]
        instance_id: String,
        path: Vec<String>,
        #[serde(default)]
        variants: Vec<String>,
    },
    /// Replace the `extends` style mixin list on an element or `text` node's base or variant
    /// `style` block (used for applying / switching / detaching reusable Text Styles).
    SetStyleExtends {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        #[serde(default)]
        mixins: Vec<String>,
    },
    /// Update a top-level or namespaced `token` value.
    SetToken { name: String, value: Expr },
    /// Update `@frame(x, y, width, height)` docco metadata on a component or standalone frame.
    SetFrameBounds {
        #[serde(alias = "targetId")]
        target_id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// Remove `@frame(...)` docco metadata (exact inverse of inserting frame bounds).
    RemoveFrameBounds {
        #[serde(alias = "targetId")]
        target_id: String,
    },
    /// Update a `ChildNode::Text` node's value (by `text_id` or `name`).
    SetTextValue {
        #[serde(alias = "textId")]
        text_id: String,
        value: Expr,
    },
    /// Insert a child `ElementNode` into `parent_id` (optionally at `index`, else appended).
    /// Returns exact inverse `RemoveChildElement`.
    InsertChildElement {
        #[serde(alias = "parentId")]
        parent_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        element: Box<ElementNode>,
    },
    /// Remove a direct child `ElementNode` (by `child_id` or alias) from `parent_id`.
    /// Returns exact inverse `InsertChildElement` with its original index.
    RemoveChildElement {
        #[serde(alias = "parentId")]
        parent_id: String,
        #[serde(alias = "childId")]
        child_id: String,
    },
    /// Create a new top-level component (`public component <Name> { render <root_tag> { ... } }`).
    CreateComponent {
        name: String,
        #[serde(default = "default_true", alias = "isPublic")]
        is_public: bool,
        #[serde(default = "default_root_tag", alias = "rootTag")]
        root_tag: String,
    },
    /// Remove a top-level component by name (exact inverse of `CreateComponent`).
    RemoveComponent { name: String },
    /// Restore a previously removed top-level component at its original index.
    RestoreComponent {
        component: Box<ComponentDecl>,
        index: usize,
    },
    /// Upsert (replace or append) a single top-level component from raw `.pc` source text.
    /// Scoped to `FieldPath` `pc/<file>/component/<name>` so parallel participants can author
    /// distinct components inside the exact same `.pc` playground file with commutative merge
    /// and algebraic per-session undo.
    UpsertComponentSource {
        name: String,
        source: String,
    },
    /// Lift an existing element into a new top-level `public component <Name>` and replace its
    /// original site with an instance `<Name>` (Figma/Paperclip `Create Component ⌥⌘K`).
    ConvertToComponent {
        #[serde(alias = "elementId")]
        element_id: String,
        name: String,
    },
    /// Exact inverse of `ConvertToComponent`: restore original element and remove created component.
    RevertConvertedComponent {
        #[serde(alias = "instanceId")]
        instance_id: String,
        #[serde(alias = "componentName")]
        component_name: String,
        original: Box<ElementNode>,
    },
    /// Detach a component instance into its expanded concrete subtree with slot inserts applied.
    DetachInstance {
        #[serde(alias = "instanceId")]
        instance_id: String,
    },
    /// Exact inverse of `DetachInstance`: swap detached subtree back to the original instance.
    RestoreDetachedInstance {
        #[serde(alias = "elementId")]
        element_id: String,
        instance: Box<ElementNode>,
    },
    /// Wrap an element inside a `slot <name> { <element> }` fallback block (Paperclip `Convert to Slot`).
    ConvertToSlot {
        #[serde(alias = "elementId")]
        element_id: String,
        name: String,
    },
    /// Exact inverse of `ConvertToSlot`: unwrap a `slot` back into its first child (or remove if empty).
    UnwrapSlot {
        #[serde(alias = "slotId")]
        slot_id: String,
    },
    /// Insert a new empty `slot <name>` inside `parent_id` (component or element).
    AddSlot {
        #[serde(alias = "parentId")]
        parent_id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    /// Remove a `slot` by `slot_id` from `parent_id`.
    RemoveSlot {
        #[serde(alias = "parentId")]
        parent_id: String,
        #[serde(alias = "slotId")]
        slot_id: String,
    },
    /// Insert an element into an instance's named slot (`insert <slot_name> { ... }`, or direct child for `"children"`).
    InsertIntoSlot {
        #[serde(alias = "instanceId")]
        instance_id: String,
        #[serde(alias = "slotName")]
        slot_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
        element: Box<ElementNode>,
    },
    /// Materialize an explicit `insert <slot_name> { ...children }` on an instance (copy-on-write
    /// override of a fallback or empty slot). Returns exact inverse `DeleteNode` on the new insert.
    OverrideSlot {
        #[serde(alias = "instanceId")]
        instance_id: String,
        #[serde(alias = "slotName")]
        slot_name: String,
        #[serde(default)]
        children: Vec<ChildNode>,
    },
    /// Remove a child element from an instance's named slot.
    RemoveFromSlot {
        #[serde(alias = "instanceId")]
        instance_id: String,
        #[serde(alias = "slotName")]
        slot_name: String,
        #[serde(alias = "childId")]
        child_id: String,
    },
    /// Move any child node (`Element`, `Slot`, `Text`) before, inside, or after `target_id`.
    /// `target_id` may be an AST node ID, component ID, or virtual instance slot ID `"{instance_id}.{slot_id}"`.
    MoveNode {
        #[serde(alias = "nodeId")]
        node_id: String,
        #[serde(alias = "targetId")]
        target_id: String,
        position: MovePosition,
    },
    /// Exact inverse of `MoveNode` / `DeleteNode`: re-insert a `ChildNode` at `(parent_id, index)`.
    RestoreChildNode {
        #[serde(alias = "parentId")]
        parent_id: String,
        index: usize,
        node: Box<ChildNode>,
    },
    /// Rename a Component (updating same-file instances), Element alias, Slot name, or Insert name.
    RenameNode {
        #[serde(alias = "nodeId")]
        node_id: String,
        name: String,
    },
    /// Delete any Component, Element, Instance, Slot, Insert, or Text node by `node_id`.
    DeleteNode {
        #[serde(alias = "nodeId")]
        node_id: String,
    },
    /// Ensure `import "<path>" as <namespace>` exists in the document (idempotent if already
    /// imported by `path` or `namespace`). Returns exact inverse `RemoveImport` when newly added.
    EnsureImport { path: String, namespace: String },
    /// Remove an `import` matching `namespace` (exact inverse of a newly added `EnsureImport`).
    RemoveImport { path: String, namespace: String },
    /// Set or insert a declaration inside a self-targeting pseudo style block (`style ":hover"`,
    /// `style "::placeholder"`, etc.) on an element. Exact inverse is `SetElementPseudoStyleDecl`
    /// (prior value) or `RemoveElementPseudoStyleDecl`.
    SetElementPseudoStyleDecl {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        pseudo: String,
        property: String,
        value: Expr,
    },
    /// Remove a declaration from a self-targeting pseudo style block on an element.
    RemoveElementPseudoStyleDecl {
        #[serde(alias = "elementId")]
        element_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        pseudo: String,
        property: String,
    },
    /// Set or insert an ambient style declaration inside `slot { style [variant ...] { ... } }`.
    /// Exact inverse is `SetSlotStyleDecl` (prior value) or `RemoveSlotStyleDecl`.
    SetSlotStyleDecl {
        #[serde(alias = "slotId")]
        slot_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
        value: Expr,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "styleIndex")]
        style_index: Option<usize>,
    },
    /// Remove an ambient style declaration from `slot { style [variant ...] { ... } }`.
    RemoveSlotStyleDecl {
        #[serde(alias = "slotId")]
        slot_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        property: String,
    },
    /// Set or insert a declaration inside `style [variant ...] global "<target>" { ... }` on an
    /// element or `slot`. Exact inverse is `SetNodeGlobalStyleDecl` or `RemoveNodeGlobalStyleDecl`.
    SetNodeGlobalStyleDecl {
        #[serde(alias = "nodeId")]
        node_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        #[serde(alias = "globalTarget")]
        global_target: String,
        property: String,
        value: Expr,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "styleIndex")]
        style_index: Option<usize>,
    },
    /// Remove a declaration from `style [variant ...] global "<target>" { ... }` on an element or `slot`.
    RemoveNodeGlobalStyleDecl {
        #[serde(alias = "nodeId")]
        node_id: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        #[serde(alias = "globalTarget")]
        global_target: String,
        property: String,
    },
    /// Set or insert a declaration inside a 1-level nested `style` block of a named top-level
    /// `style` / `public style` (scoped by `variant_combo`, optional `pseudo`, and/or `global_target`).
    SetStyleMixinNestedDecl {
        #[serde(alias = "mixinName")]
        mixin_name: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        #[serde(default)]
        pseudo: Option<String>,
        #[serde(default, alias = "globalTarget")]
        global_target: Option<String>,
        property: String,
        value: Expr,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "styleIndex")]
        style_index: Option<usize>,
    },
    /// Remove a declaration from a 1-level nested `style` block of a named top-level `style`.
    RemoveStyleMixinNestedDecl {
        #[serde(alias = "mixinName")]
        mixin_name: String,
        #[serde(default, alias = "variantCombo")]
        variant_combo: Vec<String>,
        #[serde(default)]
        pseudo: Option<String>,
        #[serde(default, alias = "globalTarget")]
        global_target: Option<String>,
        property: String,
    },
    /// Duplicate a Component, Element, Instance, Slot, Insert, or Text node right after itself
    /// with freshly assigned unique IDs. Exact inverse is `DeleteNode` on the new duplicate ID.
    DuplicateNode {
        #[serde(alias = "nodeId")]
        node_id: String,
    },
    /// Add a `prop <name>` declaration to a component. Exact inverse is `RemoveProp`.
    AddProp {
        component: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "propType")]
        prop_type: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<Expr>,
    },
    /// Remove a `prop <name>` declaration from a component. Exact inverse is `AddProp`.
    RemoveProp { component: String, name: String },
    /// Add a boolean (`states` empty) or exclusive (`states` non-empty) `variant` to a component.
    AddVariant {
        component: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        states: Vec<String>,
    },
    /// Remove a `variant` (boolean name or exclusive group name) from a component.
    RemoveVariant { component: String, name: String },
    /// Add a new top-level `token` declaration. Exact inverse is `RemoveToken`.
    AddToken {
        name: String,
        #[serde(default = "default_true", alias = "isPublic")]
        is_public: bool,
        value: Expr,
    },
    /// Remove a top-level `token` declaration. Exact inverse is `AddToken`.
    RemoveToken { name: String },
    /// Add a new top-level reusable `style <name> { ... }` mixin. Exact inverse is `RemoveStyleMixin`.
    AddStyleMixin {
        name: String,
        #[serde(default = "default_true", alias = "isPublic")]
        is_public: bool,
        #[serde(default)]
        declarations: Vec<(String, Expr)>,
    },
    /// Remove a top-level reusable `style <name>` mixin. Exact inverse is `RestoreStyleMixin`.
    RemoveStyleMixin { name: String },
    /// Exact inverse of `RemoveStyleMixin`: restores the full `StyleBlock` at its original index
    /// (preserving `extends`, `variant_combos`, `pseudo`, `doc`, and document order).
    RestoreStyleMixin {
        index: usize,
        block: Box<StyleBlock>,
    },
    /// Set or clear a timing/gate property (`duration`, `loop`, `easing`, `stagger`, `when`)
    /// inside a component's `blend` declaration. Exact inverse restores the prior value or removes it.
    SetBlendProp {
        component: String,
        #[serde(alias = "blendIndex")]
        blend_index: usize,
        property: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Expr>,
    },
    /// Update an existing stop (`stop_index: Some(i)`) or insert a new stop (`stop_index: None`,
    /// optionally at `insert_at`) inside a component's `blend` declaration.
    UpsertBlendStop {
        component: String,
        #[serde(alias = "blendIndex")]
        blend_index: usize,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "stopIndex")]
        stop_index: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none", alias = "insertAt")]
        insert_at: Option<usize>,
        at: Expr,
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        easing: Option<Expr>,
    },
    /// Retime an existing blend stop's timestamp/percentage while preserving its `state` and inline `with <curve>`.
    /// Exact inverse is `RetimeBlendStop` with the previous `at`.
    RetimeBlendStop {
        component: String,
        #[serde(alias = "blendIndex")]
        blend_index: usize,
        #[serde(alias = "stopIndex")]
        stop_index: usize,
        at: Expr,
    },
    /// Remove a stop at `stop_index` from a component's `blend` declaration.
    /// Exact inverse is `UpsertBlendStop` with `insert_at: Some(stop_index)`.
    RemoveBlendStop {
        component: String,
        #[serde(alias = "blendIndex")]
        blend_index: usize,
        #[serde(alias = "stopIndex")]
        stop_index: usize,
    },
}

fn default_true() -> bool {
    true
}

fn default_root_tag() -> String {
    "Entity".to_string()
}

impl MutationOp {
    /// Canonical hierarchical address segments within a `.pc` document.
    /// Two ops commute cleanly whenever neither address is a prefix of the other.
    pub fn address_segments(&self) -> Vec<String> {
        let combo_key = |combo: &[String]| -> String {
            if combo.is_empty() {
                "_base".to_string()
            } else {
                let mut sorted = combo.to_vec();
                sorted.sort();
                sorted.join("+")
            }
        };
        match self {
            MutationOp::SetPropDefault { component, prop, .. }
            | MutationOp::ClearPropDefault { component, prop } => {
                let mut segs = vec!["prop".to_string(), component.clone()];
                segs.extend(prop.split('.').map(str::to_string));
                segs
            }
            MutationOp::SetPropDefaultSubKey {
                component,
                prop,
                path,
                ..
            } => {
                let mut segs = vec!["prop".to_string(), component.clone()];
                segs.extend(prop.split('.').map(str::to_string));
                segs.extend(path.iter().cloned());
                segs
            }
            MutationOp::SetToken { name, .. } => {
                let mut segs = vec!["token".to_string()];
                segs.extend(name.split('.').map(str::to_string));
                segs
            }
            MutationOp::SetElementStyleDecl {
                element_id,
                variant_combo,
                property,
                ..
            }
            | MutationOp::RemoveElementStyleDecl {
                element_id,
                variant_combo,
                property,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs
            }
            MutationOp::SetOverrideStyleDecl {
                instance_id,
                path,
                variant_combo,
                property,
                ..
            }
            | MutationOp::RemoveOverrideStyleDecl {
                instance_id,
                path,
                variant_combo,
                property,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(instance_id.split('/').map(str::to_string));
                segs.push("override".to_string());
                segs.push(path.join("."));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs
            }
            MutationOp::SetOverrideAttr {
                instance_id,
                path,
                attr,
                ..
            }
            | MutationOp::RemoveOverrideAttr {
                instance_id,
                path,
                attr,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(instance_id.split('/').map(str::to_string));
                segs.push("override".to_string());
                segs.push(path.join("."));
                segs.push("attr".to_string());
                segs.push(attr.clone());
                segs
            }
            MutationOp::SetOverrideVariants {
                instance_id, path, ..
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(instance_id.split('/').map(str::to_string));
                segs.push("override".to_string());
                segs.push(path.join("."));
                segs.push("variants".to_string());
                segs
            }
            MutationOp::SetStyleExtends {
                element_id,
                variant_combo,
                ..
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push("extends".to_string());
                segs
            }
            MutationOp::SetElementStyleSubKey {
                element_id,
                variant_combo,
                property,
                path,
                ..
            }
            | MutationOp::RemoveElementStyleSubKey {
                element_id,
                variant_combo,
                property,
                path,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("style".to_string());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs.extend(path.iter().cloned());
                segs
            }
            MutationOp::SetElementTag { element_id, .. } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("tag".to_string());
                segs
            }
            MutationOp::SetElementArg {
                element_id,
                arg,
                path,
                ..
            }
            | MutationOp::RemoveElementArg {
                element_id,
                arg,
                path,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("arg".to_string());
                segs.push(arg.clone());
                segs.extend(path.iter().cloned());
                segs
            }
            MutationOp::SetFrameBounds { target_id, .. }
            | MutationOp::RemoveFrameBounds { target_id } => {
                let mut segs = vec!["frame".to_string()];
                segs.extend(target_id.split('/').map(str::to_string));
                segs
            }
            MutationOp::SetTextValue { text_id, .. } => {
                let mut segs = vec!["text".to_string()];
                segs.extend(text_id.split('/').map(str::to_string));
                segs
            }
            MutationOp::InsertChildElement {
                parent_id, element, ..
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(parent_id.split('/').map(str::to_string));
                segs.push("children".to_string());
                if !element.id.is_empty() {
                    segs.push(element.id.clone());
                } else if let Some(ref name) = element.name {
                    segs.push(name.clone());
                }
                segs
            }
            MutationOp::RemoveChildElement {
                parent_id,
                child_id,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(parent_id.split('/').map(str::to_string));
                segs.push("children".to_string());
                segs.push(child_id.clone());
                segs
            }
            MutationOp::CreateComponent { name, .. }
            | MutationOp::RemoveComponent { name }
            | MutationOp::UpsertComponentSource { name, .. } => {
                vec!["component".to_string(), name.clone()]
            }
            MutationOp::RestoreComponent { component, .. } => {
                vec!["component".to_string(), component.name.clone()]
            }
            MutationOp::ConvertToComponent {
                element_id, name, ..
            } => vec![
                "convert".to_string(),
                element_id.clone(),
                name.clone(),
            ],
            MutationOp::RevertConvertedComponent {
                instance_id,
                component_name,
                ..
            } => vec![
                "convert".to_string(),
                instance_id.clone(),
                component_name.clone(),
            ],
            MutationOp::DetachInstance { instance_id } => {
                vec!["el".to_string(), instance_id.clone(), "detach".to_string()]
            }
            MutationOp::RestoreDetachedInstance { element_id, .. } => {
                vec!["el".to_string(), element_id.clone(), "detach".to_string()]
            }
            MutationOp::ConvertToSlot { element_id, .. } => {
                vec!["slot".to_string(), element_id.clone()]
            }
            MutationOp::UnwrapSlot { slot_id } => {
                vec!["slot".to_string(), slot_id.clone()]
            }
            MutationOp::AddSlot {
                parent_id, name, ..
            } => vec![
                "el".to_string(),
                parent_id.clone(),
                "slot".to_string(),
                name.clone(),
            ],
            MutationOp::RemoveSlot { parent_id, slot_id } => vec![
                "el".to_string(),
                parent_id.clone(),
                "slot".to_string(),
                slot_id.clone(),
            ],
            MutationOp::InsertIntoSlot {
                instance_id,
                slot_name,
                ..
            }
            | MutationOp::OverrideSlot {
                instance_id,
                slot_name,
                ..
            }
            | MutationOp::RemoveFromSlot {
                instance_id,
                slot_name,
                ..
            } => vec![
                "el".to_string(),
                instance_id.clone(),
                "insert".to_string(),
                slot_name.clone(),
            ],
            MutationOp::MoveNode {
                node_id, target_id, ..
            } => vec![
                "move".to_string(),
                node_id.clone(),
                target_id.clone(),
            ],
            MutationOp::RestoreChildNode { parent_id, .. } => {
                vec!["el".to_string(), parent_id.clone(), "children".to_string()]
            }
            MutationOp::RenameNode { node_id, .. } => {
                vec!["rename".to_string(), node_id.clone()]
            }
            MutationOp::DeleteNode { node_id } => {
                vec!["delete".to_string(), node_id.clone()]
            }
            MutationOp::EnsureImport { namespace, .. }
            | MutationOp::RemoveImport { namespace, .. } => {
                vec!["import".to_string(), namespace.clone()]
            }
            MutationOp::SetElementPseudoStyleDecl {
                element_id,
                variant_combo,
                pseudo,
                property,
                ..
            }
            | MutationOp::RemoveElementPseudoStyleDecl {
                element_id,
                variant_combo,
                pseudo,
                property,
            } => {
                let mut segs = vec!["el".to_string()];
                segs.extend(element_id.split('/').map(str::to_string));
                segs.push("pseudo".to_string());
                segs.push(pseudo.clone());
                segs.push(combo_key(variant_combo));
                segs.push(property.clone());
                segs
            }
            MutationOp::SetSlotStyleDecl {
                slot_id,
                variant_combo,
                property,
                ..
            }
            | MutationOp::RemoveSlotStyleDecl {
                slot_id,
                variant_combo,
                property,
            } => {
                vec![
                    "slot".to_string(),
                    slot_id.clone(),
                    "style".to_string(),
                    combo_key(variant_combo),
                    property.clone(),
                ]
            }
            MutationOp::SetNodeGlobalStyleDecl {
                node_id,
                variant_combo,
                global_target,
                property,
                ..
            }
            | MutationOp::RemoveNodeGlobalStyleDecl {
                node_id,
                variant_combo,
                global_target,
                property,
            } => {
                vec![
                    "node".to_string(),
                    node_id.clone(),
                    "global".to_string(),
                    global_target.clone(),
                    combo_key(variant_combo),
                    property.clone(),
                ]
            }
            MutationOp::SetStyleMixinNestedDecl {
                mixin_name,
                variant_combo,
                pseudo,
                global_target,
                property,
                ..
            }
            | MutationOp::RemoveStyleMixinNestedDecl {
                mixin_name,
                variant_combo,
                pseudo,
                global_target,
                property,
            } => {
                vec![
                    "mixin".to_string(),
                    mixin_name.clone(),
                    "nested".to_string(),
                    combo_key(variant_combo),
                    pseudo.clone().unwrap_or_default(),
                    global_target.clone().unwrap_or_default(),
                    property.clone(),
                ]
            }
            MutationOp::DuplicateNode { node_id } => {
                vec!["duplicate".to_string(), node_id.clone()]
            }
            MutationOp::AddProp { component, name, .. }
            | MutationOp::RemoveProp { component, name } => {
                vec!["prop".to_string(), component.clone(), name.clone()]
            }
            MutationOp::AddVariant { component, name, .. }
            | MutationOp::RemoveVariant { component, name } => {
                vec!["variant".to_string(), component.clone(), name.clone()]
            }
            MutationOp::AddToken { name, .. } | MutationOp::RemoveToken { name } => {
                let mut segs = vec!["token".to_string()];
                segs.extend(name.split('.').map(str::to_string));
                segs
            }
            MutationOp::AddStyleMixin { name, .. } | MutationOp::RemoveStyleMixin { name } => {
                vec!["styleMixin".to_string(), name.clone()]
            }
            MutationOp::RestoreStyleMixin { block, .. } => {
                vec![
                    "styleMixin".to_string(),
                    block.name.clone().unwrap_or_default(),
                ]
            }
            MutationOp::SetBlendProp {
                component,
                blend_index,
                property,
                ..
            } => vec![
                "blend".to_string(),
                component.clone(),
                blend_index.to_string(),
                "prop".to_string(),
                property.clone(),
            ],
            MutationOp::UpsertBlendStop {
                component,
                blend_index,
                ..
            }
            | MutationOp::RetimeBlendStop {
                component,
                blend_index,
                ..
            }
            | MutationOp::RemoveBlendStop {
                component,
                blend_index,
                ..
            } => vec![
                "blend".to_string(),
                component.clone(),
                blend_index.to_string(),
                "stops".to_string(),
            ],
        }
    }
}

/// Apply a single mutation to a [`Document`]. Returns `true` if a node was updated.
pub fn apply_mutation(doc: &mut Document, op: &MutationOp) -> bool {
    apply_mutation_with_inverse(doc, op).is_some()
}

/// Apply a single mutation to a [`Document`] and return its exact inverse [`MutationOp`].
/// Applying the returned inverse restores the exact prior AST state.
pub fn apply_mutation_with_inverse(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
    match op {
        MutationOp::SetPropDefault {
            component,
            prop,
            value,
        } => {
            let p = find_prop_mut(doc, component, prop)?;
            let prev = p.default.replace(value.clone());
            Some(match prev {
                Some(old) => MutationOp::SetPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                    value: old,
                },
                None => MutationOp::ClearPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                },
            })
        }
        MutationOp::SetPropDefaultSubKey {
            component,
            prop,
            path,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let p = find_prop_mut(doc, component, prop)?;
            let prev_default = p.default.clone();
            let mut next = prev_default
                .clone()
                .unwrap_or_else(|| Expr::Map(Vec::new()));
            if !set_expr_map_path(&mut next, path, value.clone()) {
                return None;
            }
            p.default = Some(next);
            Some(match prev_default {
                Some(old) => MutationOp::SetPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                    value: old,
                },
                None => MutationOp::ClearPropDefault {
                    component: component.clone(),
                    prop: prop.clone(),
                },
            })
        }
        MutationOp::ClearPropDefault { component, prop } => {
            let p = find_prop_mut(doc, component, prop)?;
            let prev = p.default.take()?;
            Some(MutationOp::SetPropDefault {
                component: component.clone(),
                prop: prop.clone(),
                value: prev,
            })
        }
        MutationOp::SetToken { name, value } => {
            if let Some((ns_name, tok_name)) = name.split_once('.') {
                if let Some(ns) = doc.namespaces.iter_mut().find(|n| n.name == ns_name) {
                    if let Some(tok) = ns.tokens.iter_mut().find(|t| t.name == tok_name) {
                        let old = std::mem::replace(&mut tok.value, value.clone());
                        return Some(MutationOp::SetToken {
                            name: name.clone(),
                            value: old,
                        });
                    }
                }
            }
            if let Some(tok) = doc.tokens.iter_mut().find(|t| t.name == *name) {
                let old = std::mem::replace(&mut tok.value, value.clone());
                return Some(MutationOp::SetToken {
                    name: name.clone(),
                    value: old,
                });
            }
            None
        }
        MutationOp::SetElementStyleDecl {
            element_id,
            variant_combo,
            property,
            value,
        } => {
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            if let Some(style) = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let block_id = next_unique_style_id(&node_id, styles);
                styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{node_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::SetElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
            value,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::SetElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: value.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style = if let Some(existing) = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                existing
            } else {
                let block_id = next_unique_style_id(&node_id, styles);
                styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: Vec::new(),
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
                styles.last_mut().unwrap()
            };
            if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                return match patch_expr_path_with_prev(&mut decl.value, path, value)? {
                    Some(old) => Some(MutationOp::SetElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                        value: old,
                    }),
                    None => Some(MutationOp::RemoveElementStyleSubKey {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        path: path.clone(),
                    }),
                };
            }
            let mut root = Expr::Map(Vec::new());
            patch_expr_path_with_prev(&mut root, path, value)?;
            style.declarations.push(Decl {
                id: format!("{}:decl:{property}", style.id),
                name: property.clone(),
                value: root,
                span: Span::default(),
            });
            Some(MutationOp::RemoveElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveElementStyleSubKey {
            element_id,
            variant_combo,
            property,
            path,
        } => {
            if path.is_empty() {
                return apply_mutation_with_inverse(
                    doc,
                    &MutationOp::RemoveElementStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                    },
                );
            }
            let target_combos = combos_for(variant_combo);
            let (_, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style = styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let decl = style.declarations.iter_mut().find(|d| d.name == *property)?;
            let removed = remove_expr_path(&mut decl.value, path)?;
            Some(MutationOp::SetElementStyleSubKey {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                path: path.clone(),
                value: removed,
            })
        }
        MutationOp::SetElementTag { element_id, tag } => {
            let next_tag = tag.trim();
            if next_tag.is_empty()
                || !next_tag
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                return None;
            }
            let el = find_element_mut(doc, element_id)?;
            if el.tag == next_tag {
                return Some(MutationOp::SetElementTag {
                    element_id: element_id.clone(),
                    tag: el.tag.clone(),
                });
            }
            let prev_tag = std::mem::replace(&mut el.tag, next_tag.to_string());
            Some(MutationOp::SetElementTag {
                element_id: element_id.clone(),
                tag: prev_tag,
            })
        }
        MutationOp::SetElementArg {
            element_id,
            arg,
            path,
            value,
        } => {
            let el = find_element_mut(doc, element_id)?;
            if path.is_empty() {
                if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                    let old = std::mem::replace(existing, value.clone());
                    return Some(MutationOp::SetElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: Vec::new(),
                        value: old,
                    });
                }
                el.args.push((arg.clone(), value.clone()));
                return Some(MutationOp::RemoveElementArg {
                    element_id: element_id.clone(),
                    arg: arg.clone(),
                    path: Vec::new(),
                });
            }
            if let Some((_, existing)) = el.args.iter_mut().find(|(k, _)| k == arg) {
                return match patch_expr_path_with_prev(existing, path, value)? {
                    Some(old) => Some(MutationOp::SetElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: path.clone(),
                        value: old,
                    }),
                    None => Some(MutationOp::RemoveElementArg {
                        element_id: element_id.clone(),
                        arg: arg.clone(),
                        path: path.clone(),
                    }),
                };
            }
            let mut root = Expr::Map(Vec::new());
            patch_expr_path_with_prev(&mut root, path, value)?;
            el.args.push((arg.clone(), root));
            Some(MutationOp::RemoveElementArg {
                element_id: element_id.clone(),
                arg: arg.clone(),
                path: Vec::new(),
            })
        }
        MutationOp::RemoveElementArg {
            element_id,
            arg,
            path,
        } => {
            let el = find_element_mut(doc, element_id)?;
            if path.is_empty() {
                let idx = el.args.iter().position(|(k, _)| k == arg)?;
                let (_, removed) = el.args.remove(idx);
                return Some(MutationOp::SetElementArg {
                    element_id: element_id.clone(),
                    arg: arg.clone(),
                    path: Vec::new(),
                    value: removed,
                });
            }
            let (_, existing) = el.args.iter_mut().find(|(k, _)| k == arg)?;
            let removed = remove_expr_path(existing, path)?;
            Some(MutationOp::SetElementArg {
                element_id: element_id.clone(),
                arg: arg.clone(),
                path: path.clone(),
                value: removed,
            })
        }
        MutationOp::RemoveElementStyleDecl {
            element_id,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let (_, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let style_idx = styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(idx);
            // Only prune an empty style block when it is the sole/last block so multi-block
            // ordering and deterministic style IDs are never perturbed on undo.
            if styles[style_idx].declarations.is_empty()
                && styles[style_idx].extends.is_empty()
                && style_idx + 1 == styles.len()
            {
                styles.remove(style_idx);
            }
            Some(MutationOp::SetElementStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetOverrideStyleDecl {
            instance_id,
            path,
            variant_combo,
            property,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let target_combos = combos_for(variant_combo);
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let ov_idx = if let Some(idx) = inst.overrides.iter().position(|o| o.path == *path) {
                idx
            } else {
                inst.overrides.push(OverrideNode {
                    id: format!("{inst_id_str}:ov:{}", path.join(".")),
                    path: path.clone(),
                    styles: Vec::new(),
                    attrs: Vec::new(),
                    variants: Vec::new(),
                    text: None,
                    span: Span::default(),
                });
                inst.overrides.len() - 1
            };
            let ov = &mut inst.overrides[ov_idx];
            let ov_id = ov.id.clone();
            if let Some(style) = ov
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetOverrideStyleDecl {
                        instance_id: instance_id.clone(),
                        path: path.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let block_id = next_unique_style_id(&ov_id, &ov.styles);
                ov.styles.push(StyleBlock {
                    id: block_id,
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{ov_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveOverrideStyleDecl {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveOverrideStyleDecl {
            instance_id,
            path,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let inst = find_element_mut(doc, instance_id)?;
            let ov_idx = inst.overrides.iter().position(|o| o.path == *path)?;
            let style_idx = inst.overrides[ov_idx]
                .styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())?;
            let decl_idx = inst.overrides[ov_idx].styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = inst.overrides[ov_idx].styles[style_idx]
                .declarations
                .remove(decl_idx);
            if inst.overrides[ov_idx].styles[style_idx].declarations.is_empty()
                && inst.overrides[ov_idx].styles[style_idx].extends.is_empty()
            {
                inst.overrides[ov_idx].styles.remove(style_idx);
            }
            if is_override_empty(&inst.overrides[ov_idx]) {
                inst.overrides.remove(ov_idx);
            }
            Some(MutationOp::SetOverrideStyleDecl {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetOverrideAttr {
            instance_id,
            path,
            attr,
            value,
        } => {
            if path.is_empty() {
                return None;
            }
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let ov_idx = if let Some(idx) = inst.overrides.iter().position(|o| o.path == *path) {
                idx
            } else {
                inst.overrides.push(OverrideNode {
                    id: format!("{inst_id_str}:ov:{}", path.join(".")),
                    path: path.clone(),
                    styles: Vec::new(),
                    attrs: Vec::new(),
                    variants: Vec::new(),
                    text: None,
                    span: Span::default(),
                });
                inst.overrides.len() - 1
            };
            let ov = &mut inst.overrides[ov_idx];
            if let Some((_, existing)) = ov.attrs.iter_mut().find(|(k, _)| k == attr) {
                let old = std::mem::replace(existing, value.clone());
                return Some(MutationOp::SetOverrideAttr {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    attr: attr.clone(),
                    value: old,
                });
            }
            ov.attrs.push((attr.clone(), value.clone()));
            Some(MutationOp::RemoveOverrideAttr {
                instance_id: instance_id.clone(),
                path: path.clone(),
                attr: attr.clone(),
            })
        }
        MutationOp::RemoveOverrideAttr {
            instance_id,
            path,
            attr,
        } => {
            let inst = find_element_mut(doc, instance_id)?;
            let ov_idx = inst.overrides.iter().position(|o| o.path == *path)?;
            let attr_idx = inst.overrides[ov_idx]
                .attrs
                .iter()
                .position(|(k, _)| k == attr)?;
            let (_, removed) = inst.overrides[ov_idx].attrs.remove(attr_idx);
            if is_override_empty(&inst.overrides[ov_idx]) {
                inst.overrides.remove(ov_idx);
            }
            Some(MutationOp::SetOverrideAttr {
                instance_id: instance_id.clone(),
                path: path.clone(),
                attr: attr.clone(),
                value: removed,
            })
        }
        MutationOp::SetOverrideVariants {
            instance_id,
            path,
            variants,
        } => {
            if path.is_empty() {
                return None;
            }
            let inst = find_element_mut(doc, instance_id)?;
            let inst_id_str = inst.id.clone();
            let mut deduped = Vec::new();
            for v in variants {
                let clean = v.trim();
                if !clean.is_empty() && !deduped.iter().any(|x| x == clean) {
                    deduped.push(clean.to_string());
                }
            }
            if let Some(ov_idx) = inst.overrides.iter().position(|o| o.path == *path) {
                let prev = std::mem::replace(&mut inst.overrides[ov_idx].variants, deduped);
                if is_override_empty(&inst.overrides[ov_idx]) {
                    inst.overrides.remove(ov_idx);
                }
                return Some(MutationOp::SetOverrideVariants {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    variants: prev,
                });
            }
            if deduped.is_empty() {
                return Some(MutationOp::SetOverrideVariants {
                    instance_id: instance_id.clone(),
                    path: path.clone(),
                    variants: Vec::new(),
                });
            }
            inst.overrides.push(OverrideNode {
                id: format!("{inst_id_str}:ov:{}", path.join(".")),
                path: path.clone(),
                styles: Vec::new(),
                attrs: Vec::new(),
                variants: deduped,
                text: None,
                span: Span::default(),
            });
            Some(MutationOp::SetOverrideVariants {
                instance_id: instance_id.clone(),
                path: path.clone(),
                variants: Vec::new(),
            })
        }
        MutationOp::SetStyleExtends {
            element_id,
            variant_combo,
            mixins,
        } => {
            let target_combos = combos_for(variant_combo);
            let (node_id, styles) = find_styled_node_styles_mut(doc, element_id)?;
            let next_refs: Vec<RefPath> = mixins
                .iter()
                .map(|m| m.trim())
                .filter(|m| !m.is_empty())
                .map(|m| RefPath {
                    segments: m.split('.').map(str::to_string).collect(),
                })
                .collect();
            let prev_mixins: Vec<String> = if let Some(style_idx) = styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.is_none())
            {
                let old = std::mem::replace(&mut styles[style_idx].extends, next_refs);
                if styles[style_idx].declarations.is_empty()
                    && styles[style_idx].extends.is_empty()
                    && style_idx + 1 == styles.len()
                {
                    styles.remove(style_idx);
                }
                old.into_iter().map(|r| r.display()).collect()
            } else {
                if !next_refs.is_empty() {
                    let next_id = next_unique_style_id(&node_id, styles);
                    styles.push(StyleBlock {
                        id: next_id,
                        is_public: false,
                        name: None,
                        variant_combos: target_combos,
                        pseudo: None,
                        global_target: None,
                        extends: next_refs,
                        declarations: Vec::new(),
                        nested_styles: Vec::new(),
                        span: Span::default(),
                    });
                }
                Vec::new()
            };
            Some(MutationOp::SetStyleExtends {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                mixins: prev_mixins,
            })
        }
        MutationOp::SetFrameBounds {
            target_id,
            x,
            y,
            width,
            height,
        } => {
            let ann = make_frame_annotation(*x, *y, *width, *height);
            let doc_slot = find_frame_doc_slot_mut(doc, target_id)?;
            let prev = upsert_doc_annotation(doc_slot, ann);
            Some(match prev.and_then(|a| extract_frame_bounds(&a)) {
                Some((ox, oy, ow, oh)) => MutationOp::SetFrameBounds {
                    target_id: target_id.clone(),
                    x: ox,
                    y: oy,
                    width: ow,
                    height: oh,
                },
                None => MutationOp::RemoveFrameBounds {
                    target_id: target_id.clone(),
                },
            })
        }
        MutationOp::RemoveFrameBounds { target_id } => {
            let doc_slot = find_frame_doc_slot_mut(doc, target_id)?;
            let comment = doc_slot.as_mut()?;
            let idx = comment.annotations.iter().position(|a| a.name == "frame")?;
            let removed = comment.annotations.remove(idx);
            let (ox, oy, ow, oh) = extract_frame_bounds(&removed)?;
            Some(MutationOp::SetFrameBounds {
                target_id: target_id.clone(),
                x: ox,
                y: oy,
                width: ow,
                height: oh,
            })
        }
        MutationOp::SetTextValue { text_id, value } => {
            let slot = find_text_value_mut(doc, text_id)?;
            let old = std::mem::replace(slot, value.clone());
            Some(MutationOp::SetTextValue {
                text_id: text_id.clone(),
                value: old,
            })
        }
        MutationOp::InsertChildElement {
            parent_id,
            index,
            element,
        } => {
            let mut new_el = (**element).clone();
            if new_el.id.trim().is_empty() {
                let base_tag = new_el
                    .name
                    .as_deref()
                    .unwrap_or(new_el.tag.as_str())
                    .to_ascii_lowercase();
                new_el.id = format!("ins-{base_tag}-{}", count_doc_elements(doc) + 1);
            }
            let child_id = new_el.id.clone();
            let parent = find_element_mut(doc, parent_id)?;
            let pos = index.unwrap_or(parent.children.len()).min(parent.children.len());
            parent.children.insert(pos, ChildNode::Element(new_el));
            Some(MutationOp::RemoveChildElement {
                parent_id: parent_id.clone(),
                child_id,
            })
        }
        MutationOp::RemoveChildElement {
            parent_id,
            child_id,
        } => {
            let parent = find_element_mut(doc, parent_id)?;
            let idx = parent.children.iter().position(|c| match c {
                ChildNode::Element(ce) => element_matches_segment(ce, child_id),
                _ => false,
            })?;
            let removed = parent.children.remove(idx);
            let ChildNode::Element(removed_el) = removed else {
                return None;
            };
            Some(MutationOp::InsertChildElement {
                parent_id: parent_id.clone(),
                index: Some(idx),
                element: Box::new(removed_el),
            })
        }
        MutationOp::CreateComponent {
            name,
            is_public,
            root_tag,
        } => {
            let unique = unique_component_name(doc, &to_pascal_case(name));
            let comp_id = format!("comp:{unique}");
            let root_id = format!("el:{unique}:root");
            let tag = if root_tag.trim().is_empty() {
                "Entity".to_string()
            } else {
                root_tag.trim().to_string()
            };
            doc.components.push(ComponentDecl {
                id: comp_id,
                is_public: *is_public,
                name: unique.clone(),
                implements: None,
                doc: None,
                scripts: Vec::new(),
                props: Vec::new(),
                namespaces: Vec::new(),
                variants: Vec::new(),
                transitions: Vec::new(),
                blends: Vec::new(),
                render: Some(ElementNode {
                    id: root_id,
                    namespace: None,
                    tag,
                    name: None,
                    extends: None,
                    args: Vec::new(),
                    styles: Vec::new(),
                    overrides: Vec::new(),
                    children: Vec::new(),
                    doc: None,
                    span: Span::default(),
                }),
                span: Span::default(),
            });
            Some(MutationOp::RemoveComponent { name: unique })
        }
        MutationOp::RemoveComponent { name } => {
            let idx = doc
                .components
                .iter()
                .position(|c| c.name == *name || c.id == *name)?;
            let removed = doc.components.remove(idx);
            Some(MutationOp::RestoreComponent {
                component: Box::new(removed),
                index: idx,
            })
        }
        MutationOp::RestoreComponent { component, index } => {
            let name = component.name.clone();
            if let Some(existing_idx) = doc.components.iter().position(|c| c.name == name) {
                let replaced = doc.components.remove(existing_idx);
                let pos = (*index).min(doc.components.len());
                doc.components.insert(pos, (**component).clone());
                Some(MutationOp::RestoreComponent {
                    component: Box::new(replaced),
                    index: existing_idx,
                })
            } else {
                let pos = (*index).min(doc.components.len());
                doc.components.insert(pos, (**component).clone());
                Some(MutationOp::RemoveComponent { name })
            }
        }
        MutationOp::UpsertComponentSource { name, source } => {
            let parsed = crate::parser::parse_document(source, "__upsert__.pc").ok()?;
            let new_comp = parsed
                .components
                .iter()
                .find(|c| c.name == *name)
                .or_else(|| parsed.components.first())?
                .clone();
            let target_name = new_comp.name.clone();
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.name == *name || c.name == target_name)
            {
                let previous = std::mem::replace(&mut doc.components[idx], new_comp);
                Some(MutationOp::RestoreComponent {
                    component: Box::new(previous),
                    index: idx,
                })
            } else {
                doc.components.push(new_comp);
                Some(MutationOp::RemoveComponent { name: target_name })
            }
        }
        MutationOp::ConvertToComponent { element_id, name } => {
            let desired = if name.trim().is_empty() {
                find_element_ref(doc, element_id)
                    .and_then(|e| e.name.clone().or_else(|| Some(e.tag.clone())))
                    .unwrap_or_else(|| "Component".to_string())
            } else {
                name.clone()
            };
            let comp_name = unique_component_name(doc, &to_pascal_case(&desired));
            let instance_id = format!("inst:{comp_name}:{}", count_doc_elements(doc));
            let mut instance = ElementNode {
                id: instance_id.clone(),
                namespace: None,
                tag: comp_name.clone(),
                name: None,
                extends: None,
                args: Vec::new(),
                styles: Vec::new(),
                overrides: Vec::new(),
                children: Vec::new(),
                doc: None,
                span: Span::default(),
            };
            // Preserve the element's alias on the replacement instance if it had one.
            let original = replace_element_by_id(doc, element_id, |el| {
                instance.name = el.name.clone();
                instance.clone()
            })?;
            let mut lifted = original.clone();
            lifted.name = None;
            let comp = ComponentDecl {
                id: format!("comp:{comp_name}"),
                is_public: true,
                name: comp_name.clone(),
                implements: None,
                doc: lifted.doc.take(),
                scripts: Vec::new(),
                props: Vec::new(),
                namespaces: Vec::new(),
                variants: Vec::new(),
                transitions: Vec::new(),
                blends: Vec::new(),
                render: Some(lifted),
                span: Span::default(),
            };
            doc.components.insert(0, comp);
            Some(MutationOp::RevertConvertedComponent {
                instance_id,
                component_name: comp_name,
                original: Box::new(original),
            })
        }
        MutationOp::RevertConvertedComponent {
            instance_id,
            component_name,
            original,
        } => {
            let target_id = original.id.clone();
            let comp_name = component_name.clone();
            replace_element_by_id(doc, instance_id, |_| (**original).clone())?;
            if let Some(idx) = doc.components.iter().position(|c| c.name == comp_name) {
                doc.components.remove(idx);
            }
            Some(MutationOp::ConvertToComponent {
                element_id: target_id,
                name: comp_name,
            })
        }
        MutationOp::DetachInstance { instance_id } => {
            let inst_snapshot = find_element_ref(doc, instance_id)?.clone();
            if inst_snapshot.namespace.is_some() {
                return None;
            }
            let comp = doc
                .components
                .iter()
                .find(|c| c.name == inst_snapshot.tag)?
                .clone();
            let mut expanded = comp.render?.clone();
            let detached_id = format!("detached:{}:{}", inst_snapshot.id, count_doc_elements(doc));
            expanded.id = detached_id.clone();
            if inst_snapshot.name.is_some() {
                expanded.name = inst_snapshot.name.clone();
            }
            for (k, v) in &inst_snapshot.args {
                if let Some((_, existing)) = expanded.args.iter_mut().find(|(ek, _)| ek == k) {
                    *existing = v.clone();
                } else {
                    expanded.args.push((k.clone(), v.clone()));
                }
            }
            substitute_instance_slots(&mut expanded, &inst_snapshot.children);
            let old_inst = replace_element_by_id(doc, instance_id, |_| expanded.clone())?;
            Some(MutationOp::RestoreDetachedInstance {
                element_id: detached_id,
                instance: Box::new(old_inst),
            })
        }
        MutationOp::RestoreDetachedInstance {
            element_id,
            instance,
        } => {
            let inst_id = instance.id.clone();
            replace_element_by_id(doc, element_id, |_| (**instance).clone())?;
            Some(MutationOp::DetachInstance {
                instance_id: inst_id,
            })
        }
        MutationOp::ConvertToSlot { element_id, name } => {
            let raw_name = if name.trim().is_empty() {
                "children".to_string()
            } else {
                sanitize_ident(name)
            };
            let unique_name = unique_slot_name_for_element(doc, element_id, &raw_name);
            let slot_id = format!("slot:{unique_name}:{}", count_doc_elements(doc));
            let wrapped = wrap_element_in_slot(doc, element_id, &slot_id, &unique_name);
            if !wrapped {
                return None;
            }
            Some(MutationOp::UnwrapSlot { slot_id })
        }
        MutationOp::UnwrapSlot { slot_id } => {
            let (parent_id, idx, removed_slot) = unwrap_or_remove_slot(doc, slot_id)?;
            if let Some(first_el_id) = removed_slot.first_element_id {
                Some(MutationOp::ConvertToSlot {
                    element_id: first_el_id,
                    name: removed_slot.slot_name,
                })
            } else {
                Some(MutationOp::RestoreChildNode {
                    parent_id,
                    index: idx,
                    node: Box::new(removed_slot.original_node),
                })
            }
        }
        MutationOp::AddSlot {
            parent_id,
            name,
            index,
        } => {
            let raw_name = if name.trim().is_empty() {
                "children".to_string()
            } else {
                sanitize_ident(name)
            };
            let target_el_id = resolve_container_element_id(doc, parent_id)?;
            let unique_name = unique_slot_name_for_element(doc, &target_el_id, &raw_name);
            let slot_id = format!("slot:{unique_name}:{}", count_doc_elements(doc));
            let parent = find_element_mut(doc, &target_el_id)?;
            let pos = index.unwrap_or(parent.children.len()).min(parent.children.len());
            parent.children.insert(
                pos,
                ChildNode::Slot {
                    id: slot_id.clone(),
                    name: unique_name,
                    styles: Vec::new(),
                    children: Vec::new(),
                    span: Span::default(),
                },
            );
            Some(MutationOp::RemoveSlot {
                parent_id: target_el_id,
                slot_id,
            })
        }
        MutationOp::RemoveSlot { parent_id, slot_id } => {
            let target_el_id = resolve_container_element_id(doc, parent_id)?;
            let parent = find_element_mut(doc, &target_el_id)?;
            let idx = parent.children.iter().position(|c| match c {
                ChildNode::Slot { id, name, .. } => id == slot_id || name == slot_id,
                _ => false,
            })?;
            let removed = parent.children.remove(idx);
            Some(MutationOp::RestoreChildNode {
                parent_id: target_el_id,
                index: idx,
                node: Box::new(removed),
            })
        }
        MutationOp::InsertIntoSlot {
            instance_id,
            slot_name,
            index,
            element,
        } => {
            let mut new_el = (**element).clone();
            if new_el.id.trim().is_empty() {
                new_el.id = format!("el:{}:{}", new_el.tag, count_doc_elements(doc));
            }
            let child_id = new_el.id.clone();
            let inst = find_element_mut(doc, instance_id)?;
            insert_child_into_instance_slot(inst, slot_name, *index, ChildNode::Element(new_el));
            Some(MutationOp::RemoveFromSlot {
                instance_id: instance_id.clone(),
                slot_name: slot_name.clone(),
                child_id,
            })
        }
        MutationOp::OverrideSlot {
            instance_id,
            slot_name,
            children,
        } => {
            let insert_id = format!(
                "ins:{instance_id}:{slot_name}:{}",
                count_doc_elements(doc)
            );
            let inst = find_element_mut(doc, instance_id)?;
            if inst
                .children
                .iter()
                .any(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
            {
                return None;
            }
            inst.children.push(ChildNode::Insert {
                id: insert_id.clone(),
                name: slot_name.clone(),
                children: children.clone(),
                span: Span::default(),
            });
            Some(MutationOp::DeleteNode { node_id: insert_id })
        }
        MutationOp::RemoveFromSlot {
            instance_id,
            slot_name,
            child_id,
        } => {
            let inst = find_element_mut(doc, instance_id)?;
            let (idx, removed) = remove_child_from_instance_slot(inst, slot_name, child_id)?;
            let ChildNode::Element(el) = removed else {
                return None;
            };
            Some(MutationOp::InsertIntoSlot {
                instance_id: instance_id.clone(),
                slot_name: slot_name.clone(),
                index: Some(idx),
                element: Box::new(el),
            })
        }
        MutationOp::MoveNode {
            node_id,
            target_id,
            position,
        } => {
            if node_id == target_id {
                return None;
            }
            // Reject moving a node into its own descendant (cycle guard).
            let raw_target_base = target_id.split('.').next().unwrap_or(target_id);
            if node_contains_id(doc, node_id, raw_target_base) {
                return None;
            }
            // Resolve virtual instance slot target `{instance_id}.{slot_id}` or `slot:{instance_id}:{slot_name}`.
            let slot_target = resolve_virtual_slot_target(doc, target_id);
            let (orig_parent_id, orig_index, moved_node) = take_child_node_by_id(doc, node_id)?;
            let inserted = if let Some((inst_id, slot_name)) = slot_target {
                if let Some(inst) = find_element_mut(doc, &inst_id) {
                    insert_child_into_instance_slot(inst, &slot_name, None, moved_node.clone());
                    true
                } else {
                    false
                }
            } else {
                place_child_node(doc, target_id, *position, moved_node.clone())
            };
            if !inserted {
                // Roll back cleanly if target wasn't valid.
                let _ = restore_child_node_at(doc, &orig_parent_id, orig_index, moved_node);
                return None;
            }
            Some(MutationOp::RestoreChildNode {
                parent_id: orig_parent_id,
                index: orig_index,
                node: Box::new(moved_node),
            })
        }
        MutationOp::RestoreChildNode {
            parent_id,
            index,
            node,
        } => {
            let nid = child_node_id(node).to_string();
            // If the node is already elsewhere in the tree (e.g. undoing MoveNode), remove it first.
            let _ = take_child_node_by_id(doc, &nid);
            if !restore_child_node_at(doc, parent_id, *index, (**node).clone()) {
                return None;
            }
            Some(MutationOp::DeleteNode { node_id: nid })
        }
        MutationOp::RenameNode { node_id, name } => {
            let trimmed = name.trim();
            // 1. Component rename (updates same-file instance references too!)
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                if trimmed.is_empty() {
                    return None;
                }
                let old_name = doc.components[idx].name.clone();
                let next_name = to_pascal_case(trimmed);
                if next_name == old_name {
                    return None;
                }
                if doc.components.iter().any(|c| c.name == next_name) {
                    return None;
                }
                doc.components[idx].name = next_name.clone();
                rewrite_instance_tags(doc, &old_name, &next_name);
                return Some(MutationOp::RenameNode {
                    node_id: doc.components[idx].id.clone(),
                    name: old_name,
                });
            }
            // 2. Element alias rename (empty name clears back to `None` so undo is exact!)
            if let Some(el) = find_element_mut(doc, node_id) {
                let old = el.name.clone().unwrap_or_default();
                let next = if trimmed.is_empty() {
                    None
                } else {
                    Some(sanitize_ident(trimmed))
                };
                if el.name == next {
                    return None;
                }
                el.name = next;
                return Some(MutationOp::RenameNode {
                    node_id: el.id.clone(),
                    name: old,
                });
            }
            if trimmed.is_empty() {
                return None;
            }
            // 3. Slot / Insert rename
            if let Some((actual_id, old_name)) = rename_slot_or_insert(doc, node_id, &sanitize_ident(trimmed)) {
                return Some(MutationOp::RenameNode {
                    node_id: actual_id,
                    name: old_name,
                });
            }
            None
        }
        MutationOp::DeleteNode { node_id } => {
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                let removed = doc.components.remove(idx);
                return Some(MutationOp::RestoreComponent {
                    component: Box::new(removed),
                    index: idx,
                });
            }
            if let Some((parent_id, index, removed)) = take_child_node_by_id(doc, node_id) {
                return Some(MutationOp::RestoreChildNode {
                    parent_id,
                    index,
                    node: Box::new(removed),
                });
            }
            None
        }
        MutationOp::EnsureImport { path, namespace } => {
            let clean_ns = sanitize_ident(namespace);
            if path.trim().is_empty() || clean_ns.is_empty() {
                return None;
            }
            if doc
                .imports
                .iter()
                .any(|imp| imp.path == *path || imp.namespace == clean_ns)
            {
                // Already imported: idempotent no-op whose inverse leaves the existing import intact!
                return Some(MutationOp::EnsureImport {
                    path: path.clone(),
                    namespace: clean_ns,
                });
            }
            doc.imports.push(ImportDecl {
                id: format!("imp:{clean_ns}"),
                path: path.clone(),
                namespace: clean_ns.clone(),
                span: Span::default(),
            });
            Some(MutationOp::RemoveImport {
                path: path.clone(),
                namespace: clean_ns,
            })
        }
        MutationOp::RemoveImport { path, namespace } => {
            let idx = doc
                .imports
                .iter()
                .position(|imp| imp.namespace == *namespace || imp.path == *path)?;
            let removed = doc.imports.remove(idx);
            Some(MutationOp::EnsureImport {
                path: removed.path,
                namespace: removed.namespace,
            })
        }
        MutationOp::SetElementPseudoStyleDecl {
            element_id,
            variant_combo,
            pseudo,
            property,
            value,
        } => {
            let clean_pseudo = pseudo.trim().to_string();
            if validate_style_pseudo(&clean_pseudo).is_err() {
                return None;
            }
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            if let Some(style) = el
                .styles
                .iter_mut()
                .find(|s| s.variant_combos == target_combos && s.pseudo.as_deref() == Some(clean_pseudo.as_str()))
            {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetElementPseudoStyleDecl {
                        element_id: element_id.clone(),
                        variant_combo: variant_combo.clone(),
                        pseudo: clean_pseudo,
                        property: property.clone(),
                        value: old,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                el.styles.push(StyleBlock {
                    id: format!("{}:pseudo:{}", el.id, el.styles.len()),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: Some(clean_pseudo.clone()),
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{}:decl:{property}", el.id),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
            Some(MutationOp::RemoveElementPseudoStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                property: property.clone(),
            })
        }
        MutationOp::RemoveElementPseudoStyleDecl {
            element_id,
            variant_combo,
            pseudo,
            property,
        } => {
            let clean_pseudo = pseudo.trim().to_string();
            let target_combos = combos_for(variant_combo);
            let el = find_element_mut(doc, element_id)?;
            let style_idx = el
                .styles
                .iter()
                .position(|s| s.variant_combos == target_combos && s.pseudo.as_deref() == Some(clean_pseudo.as_str()))?;
            let decl_idx = el.styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = el.styles[style_idx].declarations.remove(decl_idx);
            if el.styles[style_idx].declarations.is_empty() && el.styles[style_idx].extends.is_empty() {
                el.styles.remove(style_idx);
            }
            Some(MutationOp::SetElementPseudoStyleDecl {
                element_id: element_id.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                property: property.clone(),
                value: removed.value,
            })
        }
        MutationOp::SetSlotStyleDecl {
            slot_id,
            variant_combo,
            property,
            value,
            style_index,
        } => {
            let target_combos = combos_for(variant_combo);
            let styles = find_slot_styles_mut(doc, slot_id)?;
            if let Some(style) = styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.is_none()
            }) {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetSlotStyleDecl {
                        slot_id: slot_id.clone(),
                        variant_combo: variant_combo.clone(),
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = styles.len();
                let block = StyleBlock {
                    id: format!("{slot_id}:style:{idx}"),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{slot_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= styles.len()) {
                    styles.insert(pos, block);
                } else {
                    styles.push(block);
                }
            }
            Some(MutationOp::RemoveSlotStyleDecl {
                slot_id: slot_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
            })
        }
        MutationOp::RemoveSlotStyleDecl {
            slot_id,
            variant_combo,
            property,
        } => {
            let target_combos = combos_for(variant_combo);
            let styles = find_slot_styles_mut(doc, slot_id)?;
            let style_idx = styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.is_none()
            })?;
            let decl_idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(decl_idx);
            let removed_block_idx =
                if styles[style_idx].declarations.is_empty() && styles[style_idx].extends.is_empty() {
                    styles.remove(style_idx);
                    Some(style_idx)
                } else {
                    None
                };
            Some(MutationOp::SetSlotStyleDecl {
                slot_id: slot_id.clone(),
                variant_combo: variant_combo.clone(),
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::SetNodeGlobalStyleDecl {
            node_id,
            variant_combo,
            global_target,
            property,
            value,
            style_index,
        } => {
            let clean_target = crate::ast::validate_global_style_target(global_target)
                .ok()?
                .to_string();
            let target_combos = combos_for(variant_combo);
            let styles = find_node_styles_mut(doc, node_id)?;
            if let Some(style) = styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.as_deref() == Some(clean_target.as_str())
            }) {
                if let Some(decl) = style.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetNodeGlobalStyleDecl {
                        node_id: node_id.clone(),
                        variant_combo: variant_combo.clone(),
                        global_target: clean_target,
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                style.declarations.push(Decl {
                    id: format!("{}:decl:{property}", style.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = styles.len();
                let block = StyleBlock {
                    id: format!("{node_id}:global:{idx}"),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: None,
                    global_target: Some(clean_target.clone()),
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{node_id}:decl:{property}"),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= styles.len()) {
                    styles.insert(pos, block);
                } else {
                    styles.push(block);
                }
            }
            Some(MutationOp::RemoveNodeGlobalStyleDecl {
                node_id: node_id.clone(),
                variant_combo: variant_combo.clone(),
                global_target: clean_target,
                property: property.clone(),
            })
        }
        MutationOp::RemoveNodeGlobalStyleDecl {
            node_id,
            variant_combo,
            global_target,
            property,
        } => {
            let clean_target = global_target.trim().to_string();
            let target_combos = combos_for(variant_combo);
            let styles = find_node_styles_mut(doc, node_id)?;
            let style_idx = styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo.is_none()
                    && s.global_target.as_deref() == Some(clean_target.as_str())
            })?;
            let decl_idx = styles[style_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = styles[style_idx].declarations.remove(decl_idx);
            let removed_block_idx =
                if styles[style_idx].declarations.is_empty() && styles[style_idx].extends.is_empty() {
                    styles.remove(style_idx);
                    Some(style_idx)
                } else {
                    None
                };
            Some(MutationOp::SetNodeGlobalStyleDecl {
                node_id: node_id.clone(),
                variant_combo: variant_combo.clone(),
                global_target: clean_target,
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::SetStyleMixinNestedDecl {
            mixin_name,
            variant_combo,
            pseudo,
            global_target,
            property,
            value,
            style_index,
        } => {
            let clean_pseudo = pseudo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(ref p) = clean_pseudo {
                if validate_style_pseudo(p).is_err() {
                    return None;
                }
            }
            let clean_global = match global_target.as_deref() {
                Some(raw) if !raw.trim().is_empty() => {
                    Some(crate::ast::validate_global_style_target(raw).ok()?.to_string())
                }
                _ => None,
            };
            let target_combos = combos_for(variant_combo);
            if target_combos.is_empty() && clean_pseudo.is_none() && clean_global.is_none() {
                return None;
            }
            let mixin = doc
                .styles
                .iter_mut()
                .find(|s| s.name.as_deref() == Some(mixin_name.as_str()))?;
            if let Some(nested) = mixin.nested_styles.iter_mut().find(|s| {
                s.variant_combos == target_combos
                    && s.pseudo == clean_pseudo
                    && s.global_target == clean_global
            }) {
                if let Some(decl) = nested.declarations.iter_mut().find(|d| d.name == *property) {
                    let old = std::mem::replace(&mut decl.value, value.clone());
                    return Some(MutationOp::SetStyleMixinNestedDecl {
                        mixin_name: mixin_name.clone(),
                        variant_combo: variant_combo.clone(),
                        pseudo: clean_pseudo,
                        global_target: clean_global,
                        property: property.clone(),
                        value: old,
                        style_index: None,
                    });
                }
                nested.declarations.push(Decl {
                    id: format!("{}:decl:{property}", nested.id),
                    name: property.clone(),
                    value: value.clone(),
                    span: Span::default(),
                });
            } else {
                let idx = mixin.nested_styles.len();
                let block = StyleBlock {
                    id: format!("{}:nested:{idx}", mixin.id),
                    is_public: false,
                    name: None,
                    variant_combos: target_combos,
                    pseudo: clean_pseudo.clone(),
                    global_target: clean_global.clone(),
                    extends: Vec::new(),
                    declarations: vec![Decl {
                        id: format!("{}:decl:{property}", mixin.id),
                        name: property.clone(),
                        value: value.clone(),
                        span: Span::default(),
                    }],
                    nested_styles: Vec::new(),
                    span: Span::default(),
                };
                if let Some(pos) = style_index.filter(|&p| p <= mixin.nested_styles.len()) {
                    mixin.nested_styles.insert(pos, block);
                } else {
                    mixin.nested_styles.push(block);
                }
            }
            Some(MutationOp::RemoveStyleMixinNestedDecl {
                mixin_name: mixin_name.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                global_target: clean_global,
                property: property.clone(),
            })
        }
        MutationOp::RemoveStyleMixinNestedDecl {
            mixin_name,
            variant_combo,
            pseudo,
            global_target,
            property,
        } => {
            let clean_pseudo = pseudo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let clean_global = global_target
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let target_combos = combos_for(variant_combo);
            let mixin = doc
                .styles
                .iter_mut()
                .find(|s| s.name.as_deref() == Some(mixin_name.as_str()))?;
            let nested_idx = mixin.nested_styles.iter().position(|s| {
                s.variant_combos == target_combos
                    && s.pseudo == clean_pseudo
                    && s.global_target == clean_global
            })?;
            let decl_idx = mixin.nested_styles[nested_idx]
                .declarations
                .iter()
                .position(|d| d.name == *property)?;
            let removed = mixin.nested_styles[nested_idx].declarations.remove(decl_idx);
            let removed_block_idx = if mixin.nested_styles[nested_idx].declarations.is_empty()
                && mixin.nested_styles[nested_idx].extends.is_empty()
            {
                mixin.nested_styles.remove(nested_idx);
                Some(nested_idx)
            } else {
                None
            };
            Some(MutationOp::SetStyleMixinNestedDecl {
                mixin_name: mixin_name.clone(),
                variant_combo: variant_combo.clone(),
                pseudo: clean_pseudo,
                global_target: clean_global,
                property: property.clone(),
                value: removed.value,
                style_index: removed_block_idx,
            })
        }
        MutationOp::DuplicateNode { node_id } => {
            // 1. Top-level Component duplicate
            if let Some(idx) = doc
                .components
                .iter()
                .position(|c| c.id == *node_id || c.name == *node_id)
            {
                let mut cloned = doc.components[idx].clone();
                let mut copy_name = format!("{}Copy", cloned.name);
                let mut n = 2usize;
                while doc.components.iter().any(|c| c.name == copy_name) {
                    copy_name = format!("{}Copy{n}", cloned.name);
                    n += 1;
                }
                let new_comp_id = format!("dup:{}:comp", copy_name);
                cloned.id = new_comp_id.clone();
                cloned.name = copy_name;
                cloned.span = Span::default();
                // Strip any `@id(...)` doc annotation from the duplicate so two components
                // never claim the same explicit id.
                if let Some(ref mut doc_comment) = cloned.doc {
                    doc_comment.annotations.retain(|a| a.name != "id");
                }
                let mut counter = 0usize;
                if let Some(ref mut render) = cloned.render {
                    restamp_element_ids(render, &new_comp_id, &mut counter);
                }
                doc.components.insert(idx + 1, cloned);
                return Some(MutationOp::DeleteNode {
                    node_id: new_comp_id,
                });
            }
            // 2. Child node duplicate inside its parent right after itself
            let new_id = duplicate_child_node_in_doc(doc, node_id)?;
            Some(MutationOp::DeleteNode { node_id: new_id })
        }
        MutationOp::AddProp {
            component,
            name,
            prop_type,
            default,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            if comp.props.iter().any(|p| p.name == clean) {
                return None;
            }
            comp.props.push(PropDecl {
                id: format!("prop:{}:{clean}", comp.name),
                name: clean.clone(),
                optional: false,
                type_expr: prop_type.as_deref().map(TypeExpr::from_legacy_type_name),
                prop_type: prop_type.clone(),
                default: default.clone(),
                constraints: Vec::new(),
                doc: None,
                span: Span::default(),
            });
            Some(MutationOp::RemoveProp {
                component: comp.name.clone(),
                name: clean,
            })
        }
        MutationOp::RemoveProp { component, name } => {
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let idx = comp.props.iter().position(|p| p.name == *name)?;
            let removed = comp.props.remove(idx);
            Some(MutationOp::AddProp {
                component: comp.name.clone(),
                name: removed.name,
                prop_type: removed.prop_type,
                default: removed.default,
            })
        }
        MutationOp::AddVariant {
            component,
            name,
            states,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let exists = comp.variants.iter().any(|v| match &v.kind {
                VariantKind::Boolean { name: n, .. } => *n == clean,
                VariantKind::Exclusive { group, .. } => *group == clean,
            });
            if exists {
                return None;
            }
            let kind = if states.is_empty() {
                VariantKind::Boolean {
                    name: clean.clone(),
                    triggers: Vec::new(),
                }
            } else {
                let clean_states: Vec<String> = states
                    .iter()
                    .map(|s| sanitize_ident(s))
                    .filter(|s| !s.is_empty())
                    .collect();
                if clean_states.is_empty() {
                    return None;
                }
                let initial = clean_states[0].clone();
                VariantKind::Exclusive {
                    group: clean.clone(),
                    states: clean_states,
                    initial,
                    triggers: Vec::new(),
                }
            };
            comp.variants.push(VariantDecl {
                id: format!("var:{}:{clean}", comp.name),
                kind,
                span: Span::default(),
            });
            Some(MutationOp::RemoveVariant {
                component: comp.name.clone(),
                name: clean,
            })
        }
        MutationOp::RemoveVariant { component, name } => {
            let comp = doc
                .components
                .iter_mut()
                .find(|c| c.name == *component || c.id == *component)?;
            let idx = comp.variants.iter().position(|v| match &v.kind {
                VariantKind::Boolean { name: n, .. } => *n == *name,
                VariantKind::Exclusive { group, .. } => *group == *name,
            })?;
            let removed = comp.variants.remove(idx);
            let states = match removed.kind {
                VariantKind::Boolean { .. } => Vec::new(),
                VariantKind::Exclusive { states, .. } => states,
            };
            Some(MutationOp::AddVariant {
                component: comp.name.clone(),
                name: name.clone(),
                states,
            })
        }
        MutationOp::AddToken {
            name,
            is_public,
            value,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            if doc.tokens.iter().any(|t| t.name == clean) {
                return None;
            }
            doc.tokens.push(TokenDecl {
                id: format!("tok:{clean}"),
                is_public: *is_public,
                name: clean.clone(),
                type_expr: None,
                value: value.clone(),
                doc: None,
                span: Span::default(),
            });
            Some(MutationOp::RemoveToken { name: clean })
        }
        MutationOp::RemoveToken { name } => {
            let idx = doc.tokens.iter().position(|t| t.name == *name)?;
            let removed = doc.tokens.remove(idx);
            Some(MutationOp::AddToken {
                name: removed.name,
                is_public: removed.is_public,
                value: removed.value,
            })
        }
        MutationOp::AddStyleMixin {
            name,
            is_public,
            declarations,
        } => {
            let clean = sanitize_ident(name);
            if clean.is_empty() {
                return None;
            }
            if doc
                .styles
                .iter()
                .any(|s| s.name.as_deref() == Some(clean.as_str()))
            {
                return None;
            }
            let decls = declarations
                .iter()
                .map(|(prop, val)| Decl {
                    id: format!("style:{clean}:decl:{prop}"),
                    name: prop.clone(),
                    value: val.clone(),
                    span: Span::default(),
                })
                .collect();
            doc.styles.push(StyleBlock {
                id: format!("style:{clean}"),
                is_public: *is_public,
                name: Some(clean.clone()),
                variant_combos: Vec::new(),
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            });
            Some(MutationOp::RemoveStyleMixin { name: clean })
        }
        MutationOp::RemoveStyleMixin { name } => {
            let idx = doc
                .styles
                .iter()
                .position(|s| s.name.as_deref() == Some(name.as_str()))?;
            let removed = doc.styles.remove(idx);
            Some(MutationOp::RestoreStyleMixin {
                index: idx,
                block: Box::new(removed),
            })
        }
        MutationOp::RestoreStyleMixin { index, block } => {
            let name = block.name.clone().unwrap_or_default();
            let pos = (*index).min(doc.styles.len());
            doc.styles.insert(pos, (**block).clone());
            Some(MutationOp::RemoveStyleMixin { name })
        }
        MutationOp::SetBlendProp {
            component,
            blend_index,
            property,
            value,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            let existing_idx = blend.props.iter().position(|p| p.name == *property);
            match (existing_idx, value) {
                (Some(i), Some(next_val)) => {
                    let prev = std::mem::replace(&mut blend.props[i].value, next_val.clone());
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: Some(prev),
                    })
                }
                (Some(i), None) => {
                    let removed = blend.props.remove(i);
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: Some(removed.value),
                    })
                }
                (None, Some(next_val)) => {
                    blend.props.push(Decl {
                        id: format!("{}:prop:{property}", blend.id),
                        name: property.clone(),
                        value: next_val.clone(),
                        span: Span::default(),
                    });
                    Some(MutationOp::SetBlendProp {
                        component: component.clone(),
                        blend_index: *blend_index,
                        property: property.clone(),
                        value: None,
                    })
                }
                (None, None) => None,
            }
        }
        MutationOp::UpsertBlendStop {
            component,
            blend_index,
            stop_index,
            insert_at,
            at,
            state,
            easing,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            if state != "*" && state != "base" {
                let already_declared = comp.variants.iter().any(|v| match &v.kind {
                    VariantKind::Boolean { name, .. } => name == state,
                    VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == state),
                });
                if !already_declared {
                    comp.variants.push(VariantDecl {
                        id: format!("{}:v:{state}", comp.id),
                        kind: VariantKind::Boolean {
                            name: state.clone(),
                            triggers: Vec::new(),
                        },
                        span: Span::default(),
                    });
                }
            }
            let blend = comp.blends.get_mut(*blend_index)?;
            if let Some(idx) = *stop_index {
                let slot = blend.stops.get_mut(idx)?;
                let prev = slot.clone();
                slot.at = at.clone();
                slot.state = state.clone();
                slot.easing = easing.clone();
                Some(MutationOp::UpsertBlendStop {
                    component: component.clone(),
                    blend_index: *blend_index,
                    stop_index: Some(idx),
                    insert_at: None,
                    at: prev.at,
                    state: prev.state,
                    easing: prev.easing,
                })
            } else {
                let inserted_idx = insert_at
                    .map(|pos| pos.min(blend.stops.len()))
                    .unwrap_or(blend.stops.len());
                blend.stops.insert(
                    inserted_idx,
                    BlendStopDecl {
                        at: at.clone(),
                        state: state.clone(),
                        easing: easing.clone(),
                    },
                );
                Some(MutationOp::RemoveBlendStop {
                    component: component.clone(),
                    blend_index: *blend_index,
                    stop_index: inserted_idx,
                })
            }
        }
        MutationOp::RetimeBlendStop {
            component,
            blend_index,
            stop_index,
            at,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            let slot = blend.stops.get_mut(*stop_index)?;
            let prev_at = std::mem::replace(&mut slot.at, at.clone());
            Some(MutationOp::RetimeBlendStop {
                component: component.clone(),
                blend_index: *blend_index,
                stop_index: *stop_index,
                at: prev_at,
            })
        }
        MutationOp::RemoveBlendStop {
            component,
            blend_index,
            stop_index,
        } => {
            let comp = doc.components.iter_mut().find(|c| c.name == *component)?;
            let blend = comp.blends.get_mut(*blend_index)?;
            if *stop_index >= blend.stops.len() {
                return None;
            }
            let removed = blend.stops.remove(*stop_index);
            Some(MutationOp::UpsertBlendStop {
                component: component.clone(),
                blend_index: *blend_index,
                stop_index: None,
                insert_at: Some(*stop_index),
                at: removed.at,
                state: removed.state,
                easing: removed.easing,
            })
        }
    }
}

fn next_unique_style_id(node_id: &str, styles: &[StyleBlock]) -> String {
    let mut idx = styles.len();
    loop {
        let candidate = format!("{node_id}:style:{idx}");
        if !styles.iter().any(|s| s.id == candidate) {
            return candidate;
        }
        idx += 1;
    }
}

fn count_text_by_id(children: &[ChildNode], text_id: &str) -> usize {
    let mut count = 0;
    for child in children {
        match child {
            ChildNode::Text { id, .. } if id == text_id => count += 1,
            ChildNode::Element(ce) => count += count_text_by_id(&ce.children, text_id),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                count += count_text_by_id(children, text_id);
            }
            _ => {}
        }
    }
    count
}

fn count_text_by_name(children: &[ChildNode], target_name: &str) -> usize {
    let mut count = 0;
    for child in children {
        match child {
            ChildNode::Text { name, .. } if name.as_deref() == Some(target_name) => count += 1,
            ChildNode::Element(ce) => count += count_text_by_name(&ce.children, target_name),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                count += count_text_by_name(children, target_name);
            }
            _ => {}
        }
    }
    count
}

fn find_text_styles_mut<'a>(
    doc: &'a mut Document,
    text_id: &str,
) -> Option<(String, &'a mut Vec<StyleBlock>)> {
    fn walk_by_id<'a>(
        children: &'a mut [ChildNode],
        text_id: &str,
    ) -> Option<(String, &'a mut Vec<StyleBlock>)> {
        for child in children {
            match child {
                ChildNode::Text { id, styles, .. } if id == text_id => {
                    return Some((id.clone(), styles));
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = walk_by_id(&mut ce.children, text_id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if let Some(found) = walk_by_id(children, text_id) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn walk_by_name<'a>(
        children: &'a mut [ChildNode],
        target_name: &str,
    ) -> Option<(String, &'a mut Vec<StyleBlock>)> {
        for child in children {
            match child {
                ChildNode::Text {
                    id, name, styles, ..
                } if name.as_deref() == Some(target_name) => {
                    return Some((id.clone(), styles));
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = walk_by_name(&mut ce.children, target_name) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if let Some(found) = walk_by_name(children, target_name) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // Pass 1: exact AST `id` match (recursing cleanly through Elements, Slots, and Inserts).
    let has_id = doc.components.iter().any(|c| {
        c.render
            .as_ref()
            .is_some_and(|r| count_text_by_id(&r.children, text_id) > 0)
    }) || doc
        .frames
        .iter()
        .any(|f| count_text_by_id(&f.children, text_id) > 0);
    if has_id {
        for comp in &mut doc.components {
            if let Some(ref mut root) = comp.render {
                if let Some(found) = walk_by_id(&mut root.children, text_id) {
                    return Some(found);
                }
            }
        }
        for frame in &mut doc.frames {
            if let Some(found) = walk_by_id(&mut frame.children, text_id) {
                return Some(found);
            }
        }
        return None;
    }

    // Pass 2: allow `name` lookup ONLY when unambiguous across the entire document.
    let name_matches: usize = doc
        .components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .map(|r| count_text_by_name(&r.children, text_id))
        .sum::<usize>()
        + doc
            .frames
            .iter()
            .map(|f| count_text_by_name(&f.children, text_id))
            .sum::<usize>();
    if name_matches != 1 {
        return None;
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(found) = walk_by_name(&mut root.children, text_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = walk_by_name(&mut frame.children, text_id) {
            return Some(found);
        }
    }
    None
}

/// Find the mutable `styles` vector for either an `ElementNode` OR a `ChildNode::Text` by ID.
fn find_styled_node_styles_mut<'a>(
    doc: &'a mut Document,
    node_id: &str,
) -> Option<(String, &'a mut Vec<StyleBlock>)> {
    let has_el = find_element_mut(doc, node_id).is_some();
    if has_el {
        let el = find_element_mut(doc, node_id)?;
        let id = el.id.clone();
        return Some((id, &mut el.styles));
    }
    find_text_styles_mut(doc, node_id)
}

fn find_text_value_mut<'a>(doc: &'a mut Document, text_id: &str) -> Option<&'a mut Expr> {
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(found) = find_text_in_element_mut(root, text_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_text_in_element_mut(frame, text_id) {
            return Some(found);
        }
    }
    None
}

fn find_text_in_element_mut<'a>(el: &'a mut ElementNode, text_id: &str) -> Option<&'a mut Expr> {
    for child in &mut el.children {
        match child {
            ChildNode::Text { id, name, value, .. } => {
                if id == text_id || name.as_deref() == Some(text_id) {
                    return Some(value);
                }
            }
            ChildNode::Element(ce) => {
                if let Some(found) = find_text_in_element_mut(ce, text_id) {
                    return Some(found);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    match nested {
                        ChildNode::Text { id, name, value, .. }
                            if id == text_id || name.as_deref() == Some(text_id) =>
                        {
                            return Some(value);
                        }
                        ChildNode::Element(ce) => {
                            if let Some(found) = find_text_in_element_mut(ce, text_id) {
                                return Some(found);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    None
}

fn count_doc_elements(doc: &Document) -> usize {
    fn count_el(el: &ElementNode) -> usize {
        1 + el
            .children
            .iter()
            .map(|c| match c {
                ChildNode::Element(ce) => count_el(ce),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => children
                    .iter()
                    .map(|nc| match nc {
                        ChildNode::Element(ce) => count_el(ce),
                        _ => 0,
                    })
                    .sum(),
                ChildNode::Text { .. } => 0,
            })
            .sum::<usize>()
    }
    doc.components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .map(count_el)
        .sum::<usize>()
        + doc.frames.iter().map(count_el).sum::<usize>()
}

fn combos_for(variant_combo: &[String]) -> Vec<Vec<String>> {
    if variant_combo.is_empty() {
        Vec::new()
    } else {
        vec![variant_combo.to_vec()]
    }
}

fn set_expr_map_path(target: &mut Expr, path: &[String], value: Expr) -> bool {
    let Some((head, tail)) = path.split_first() else {
        return false;
    };
    let Expr::Map(entries) = target else {
        return false;
    };
    if tail.is_empty() {
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
            *existing = value;
        } else {
            entries.push((head.clone(), value));
        }
        return true;
    }
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
        if !matches!(existing, Expr::Map(_)) {
            *existing = Expr::Map(Vec::new());
        }
        set_expr_map_path(existing, tail, value)
    } else {
        let mut child = Expr::Map(Vec::new());
        if set_expr_map_path(&mut child, tail, value) {
            entries.push((head.clone(), child));
            true
        } else {
            false
        }
    }
}

fn find_prop_mut<'a>(
    doc: &'a mut Document,
    component: &str,
    prop: &str,
) -> Option<&'a mut PropDecl> {
    let comp = doc.components.iter_mut().find(|c| c.name == component)?;
    if let Some((ns_name, prop_name)) = prop.split_once('.') {
        if let Some(ns_idx) = comp.namespaces.iter().position(|n| n.name == ns_name) {
            if let Some(p_idx) = comp.namespaces[ns_idx]
                .props
                .iter()
                .position(|p| p.name == prop_name)
            {
                return Some(&mut comp.namespaces[ns_idx].props[p_idx]);
            }
        }
    }
    if let Some(p_idx) = comp.props.iter().position(|p| p.name == prop) {
        return Some(&mut comp.props[p_idx]);
    }
    for ns in &mut comp.namespaces {
        if let Some(p) = ns.props.iter_mut().find(|p| p.name == prop) {
            return Some(p);
        }
    }
    None
}

fn make_frame_annotation(x: f64, y: f64, width: f64, height: f64) -> DocAnnotation {
    DocAnnotation {
        name: "frame".to_string(),
        args: vec![
            CallArg {
                name: Some("x".to_string()),
                value: Expr::Number(x),
            },
            CallArg {
                name: Some("y".to_string()),
                value: Expr::Number(y),
            },
            CallArg {
                name: Some("width".to_string()),
                value: Expr::Number(width),
            },
            CallArg {
                name: Some("height".to_string()),
                value: Expr::Number(height),
            },
        ],
    }
}

fn extract_frame_bounds(ann: &DocAnnotation) -> Option<(f64, f64, f64, f64)> {
    ann.frame_bounds()
}

fn find_frame_doc_slot_mut<'a>(
    doc: &'a mut Document,
    target_id: &str,
) -> Option<&'a mut Option<DocComment>> {
    if let Some(idx) = doc.components.iter().position(|c| {
        c.id == target_id
            || c.name == target_id
            || c.render.as_ref().is_some_and(|r| r.id == target_id)
    }) {
        return Some(&mut doc.components[idx].doc);
    }
    find_element_mut(doc, target_id).map(|el| &mut el.doc)
}

/// Patch a nested path in `expr`, returning `Some(Some(prev))` if an existing value was replaced,
/// `Some(None)` if a new key was inserted, or `None` if the path was invalid (e.g. out-of-bounds index).
fn patch_expr_path_with_prev(
    expr: &mut Expr,
    path: &[String],
    value: &Expr,
) -> Option<Option<Expr>> {
    let Some((head, tail)) = path.split_first() else {
        let prev = std::mem::replace(expr, value.clone());
        return Some(Some(prev));
    };
    if let Ok(idx) = head.parse::<usize>() {
        if let Expr::List(items) = expr {
            if idx < items.len() {
                return patch_expr_path_with_prev(&mut items[idx], tail, value);
            }
        }
        return None;
    }
    if !matches!(expr, Expr::Map(_)) {
        *expr = Expr::Map(Vec::new());
    }
    if let Expr::Map(entries) = expr {
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == head) {
            return patch_expr_path_with_prev(existing, tail, value);
        }
        let mut next = if tail.is_empty() {
            value.clone()
        } else {
            Expr::Map(Vec::new())
        };
        if !tail.is_empty() {
            patch_expr_path_with_prev(&mut next, tail, value)?;
        }
        entries.push((head.clone(), next));
        return Some(None);
    }
    None
}

fn remove_expr_path(expr: &mut Expr, path: &[String]) -> Option<Expr> {
    let (head, tail) = path.split_first()?;
    if let Ok(idx) = head.parse::<usize>() {
        if let Expr::List(items) = expr {
            if idx < items.len() {
                if tail.is_empty() {
                    return Some(items.remove(idx));
                }
                return remove_expr_path(&mut items[idx], tail);
            }
        }
        return None;
    }
    if let Expr::Map(entries) = expr {
        if tail.is_empty() {
            let pos = entries.iter().position(|(k, _)| k == head)?;
            return Some(entries.remove(pos).1);
        }
        let (_, child) = entries.iter_mut().find(|(k, _)| k == head)?;
        return remove_expr_path(child, tail);
    }
    None
}

fn upsert_doc_annotation(
    doc: &mut Option<DocComment>,
    ann: DocAnnotation,
) -> Option<DocAnnotation> {
    let comment = doc.get_or_insert_with(DocComment::default);
    if let Some(existing) = comment.annotations.iter_mut().find(|a| a.name == ann.name) {
        Some(std::mem::replace(existing, ann))
    } else {
        comment.annotations.push(ann);
        None
    }
}

fn element_matches_segment(el: &ElementNode, seg: &str) -> bool {
    if el.id == seg || el.name.as_deref() == Some(seg) || (el.name.is_none() && el.tag == seg) {
        return true;
    }
    if let Some(ref doc) = el.doc {
        if let Some(ann) = doc.annotations.iter().find(|a| a.name == "id") {
            if let Some(first) = ann.args.first() {
                if let Expr::Str(s) = &first.value {
                    if s == seg {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn is_override_empty(ov: &OverrideNode) -> bool {
    ov.styles.is_empty() && ov.attrs.is_empty() && ov.variants.is_empty() && ov.text.is_none()
}

fn find_slot_styles_in_el_mut<'a>(
    el: &'a mut ElementNode,
    slot_id: &str,
) -> Option<&'a mut Vec<StyleBlock>> {
    for ch in &mut el.children {
        match ch {
            ChildNode::Slot {
                id,
                styles,
                children,
                ..
            } => {
                if id == slot_id {
                    return Some(styles);
                }
                for sub in children {
                    if let ChildNode::Element(cel) = sub {
                        if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
                            return Some(found);
                        }
                    }
                }
            }
            ChildNode::Element(cel) => {
                if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
                    return Some(found);
                }
            }
            ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(cel) = sub {
                        if let Some(found) = find_slot_styles_in_el_mut(cel, slot_id) {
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

fn find_slot_styles_mut<'a>(doc: &'a mut Document, slot_id: &str) -> Option<&'a mut Vec<StyleBlock>> {
    for comp in &mut doc.components {
        if let Some(ref mut render) = comp.render {
            if let Some(found) = find_slot_styles_in_el_mut(render, slot_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_slot_styles_in_el_mut(frame, slot_id) {
            return Some(found);
        }
    }
    None
}

fn find_node_styles_mut<'a>(doc: &'a mut Document, node_id: &str) -> Option<&'a mut Vec<StyleBlock>> {
    // Check elements first; if not found, check slots.
    let is_element = find_element_mut(doc, node_id).is_some();
    if is_element {
        return find_element_mut(doc, node_id).map(|el| &mut el.styles);
    }
    find_slot_styles_mut(doc, node_id)
}

fn find_element_mut<'a>(doc: &'a mut Document, id: &str) -> Option<&'a mut ElementNode> {
    if let Some((scope, rest)) = id.split_once('/') {
        for comp in &mut doc.components {
            if comp.name == scope {
                if let Some(ref mut render) = comp.render {
                    if let Some(found) = find_scoped_in_element_mut(render, rest) {
                        return Some(found);
                    }
                }
            } else if let Some(ref mut render) = comp.render {
                if let Some(scoped_root) = find_in_element_mut(render, scope) {
                    if let Some(found) = find_scoped_in_element_mut(scoped_root, rest) {
                        return Some(found);
                    }
                }
            }
        }
        for frame in &mut doc.frames {
            if element_matches_segment(frame, scope) {
                if let Some(found) = find_scoped_in_element_mut(frame, rest) {
                    return Some(found);
                }
            } else if let Some(scoped_root) = find_in_element_mut(frame, scope) {
                if let Some(found) = find_scoped_in_element_mut(scoped_root, rest) {
                    return Some(found);
                }
            }
        }
        return None;
    }
    for comp in &mut doc.components {
        if let Some(ref mut render) = comp.render {
            if let Some(found) = find_in_element_mut(render, id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(found) = find_in_element_mut(frame, id) {
            return Some(found);
        }
    }
    None
}

fn find_scoped_in_element_mut<'a>(
    el: &'a mut ElementNode,
    path: &str,
) -> Option<&'a mut ElementNode> {
    if let Some((head, tail)) = path.split_once('/') {
        if let Some(next) = find_in_element_mut(el, head) {
            return find_scoped_in_element_mut(next, tail);
        }
        return None;
    }
    find_in_element_mut(el, path)
}

fn find_in_element_mut<'a>(el: &'a mut ElementNode, id: &str) -> Option<&'a mut ElementNode> {
    if element_matches_segment(el, id) {
        return Some(el);
    }
    for child in &mut el.children {
        match child {
            ChildNode::Element(c) => {
                if let Some(found) = find_in_element_mut(c, id) {
                    return Some(found);
                }
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(c) = nested {
                        if let Some(found) = find_in_element_mut(c, id) {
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

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("Component{out}")
    } else {
        out
    }
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else if ch == '-' || ch.is_whitespace() {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("item_{out}")
    } else {
        out
    }
}

fn unique_component_name(doc: &Document, base: &str) -> String {
    let mut candidate = base.to_string();
    let mut i = 1usize;
    while doc.components.iter().any(|c| c.name == candidate) {
        i += 1;
        candidate = format!("{base}{i}");
    }
    candidate
}

fn find_element_ref<'a>(doc: &'a Document, id: &str) -> Option<&'a ElementNode> {
    fn walk<'a>(el: &'a ElementNode, id: &str) -> Option<&'a ElementNode> {
        if element_matches_segment(el, id) {
            return Some(el);
        }
        for child in &el.children {
            match child {
                ChildNode::Element(c) => {
                    if let Some(found) = walk(c, id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(c) = nested {
                            if let Some(found) = walk(c, id) {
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
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(found) = walk(root, id) {
                return Some(found);
            }
        }
    }
    for frame in &doc.frames {
        if let Some(found) = walk(frame, id) {
            return Some(found);
        }
    }
    None
}

fn replace_element_by_id<F>(
    doc: &mut Document,
    target_id: &str,
    mut make_replacement: F,
) -> Option<ElementNode>
where
    F: FnMut(&ElementNode) -> ElementNode,
{
    fn walk_children<F>(
        children: &mut [ChildNode],
        target_id: &str,
        make_replacement: &mut F,
    ) -> Option<ElementNode>
    where
        F: FnMut(&ElementNode) -> ElementNode,
    {
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if element_matches_segment(el, target_id) {
                        let repl = make_replacement(el);
                        return Some(std::mem::replace(el, repl));
                    }
                    if let Some(found) = walk_children(&mut el.children, target_id, make_replacement)
                    {
                        return Some(found);
                    }
                }
                ChildNode::Slot {
                    children: nested, ..
                }
                | ChildNode::Insert {
                    children: nested, ..
                } => {
                    if let Some(found) = walk_children(nested, target_id, make_replacement) {
                        return Some(found);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if element_matches_segment(root, target_id) {
                let repl = make_replacement(root);
                return Some(std::mem::replace(root, repl));
            }
            if let Some(found) = walk_children(&mut root.children, target_id, &mut make_replacement)
            {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        if element_matches_segment(frame, target_id) {
            let repl = make_replacement(frame);
            return Some(std::mem::replace(frame, repl));
        }
        if let Some(found) = walk_children(&mut frame.children, target_id, &mut make_replacement) {
            return Some(found);
        }
    }
    None
}

fn substitute_instance_slots(el: &mut ElementNode, instance_children: &[ChildNode]) {
    let mut inserts: std::collections::HashMap<String, Vec<ChildNode>> =
        std::collections::HashMap::new();
    let mut direct_children: Vec<ChildNode> = Vec::new();
    for ch in instance_children {
        match ch {
            ChildNode::Insert { name, children, .. } => {
                inserts.entry(name.clone()).or_default().extend(children.clone());
            }
            other => direct_children.push(other.clone()),
        }
    }
    if !direct_children.is_empty() {
        inserts
            .entry("children".to_string())
            .or_default()
            .extend(direct_children);
    }

    fn walk(el: &mut ElementNode, inserts: &std::collections::HashMap<String, Vec<ChildNode>>) {
        let mut next_children = Vec::with_capacity(el.children.len());
        for child in std::mem::take(&mut el.children) {
            match child {
                ChildNode::Slot { name, children, .. } => {
                    if let Some(provided) = inserts.get(&name) {
                        next_children.extend(provided.clone());
                    } else {
                        next_children.extend(children);
                    }
                }
                ChildNode::Element(mut ce) => {
                    walk(&mut ce, inserts);
                    next_children.push(ChildNode::Element(ce));
                }
                other => next_children.push(other),
            }
        }
        el.children = next_children;
    }

    walk(el, &inserts);
}

fn collect_slot_names_in_element(el: &ElementNode, out: &mut Vec<String>) {
    for child in &el.children {
        match child {
            ChildNode::Slot { name, children, .. } => {
                out.push(name.clone());
                for nested in children {
                    if let ChildNode::Element(ce) = nested {
                        collect_slot_names_in_element(ce, out);
                    }
                }
            }
            ChildNode::Element(ce) => collect_slot_names_in_element(ce, out),
            ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(ce) = nested {
                        collect_slot_names_in_element(ce, out);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn element_in_tree(el: &ElementNode, id: &str) -> bool {
    if element_matches_segment(el, id) {
        return true;
    }
    el.children.iter().any(|c| child_contains_id(c, id))
}

fn unique_slot_name_for_element(doc: &Document, element_id: &str, base: &str) -> String {
    let mut existing = Vec::new();
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if element_in_tree(root, element_id) {
                collect_slot_names_in_element(root, &mut existing);
                break;
            }
        }
    }
    let mut candidate = base.to_string();
    let mut i = 1usize;
    while existing.iter().any(|s| s == &candidate) {
        i += 1;
        candidate = format!("{base}{i}");
    }
    candidate
}

fn wrap_element_in_slot(
    doc: &mut Document,
    element_id: &str,
    slot_id: &str,
    slot_name: &str,
) -> bool {
    fn walk(children: &mut [ChildNode], element_id: &str, slot_id: &str, slot_name: &str) -> bool {
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if element_matches_segment(el, element_id) {
                        let inner = el.clone();
                        *child = ChildNode::Slot {
                            id: slot_id.to_string(),
                            name: slot_name.to_string(),
                            styles: Vec::new(),
                            children: vec![ChildNode::Element(inner)],
                            span: Span::default(),
                        };
                        return true;
                    }
                    if walk(&mut el.children, element_id, slot_id, slot_name) {
                        return true;
                    }
                }
                ChildNode::Slot {
                    children: nested, ..
                }
                | ChildNode::Insert {
                    children: nested, ..
                } => {
                    if walk(nested, element_id, slot_id, slot_name) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if walk(&mut root.children, element_id, slot_id, slot_name) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        if walk(&mut frame.children, element_id, slot_id, slot_name) {
            return true;
        }
    }
    false
}

struct UnwrappedSlotInfo {
    slot_name: String,
    first_element_id: Option<String>,
    original_node: ChildNode,
}

fn unwrap_or_remove_slot(
    doc: &mut Document,
    slot_id: &str,
) -> Option<(String, usize, UnwrappedSlotInfo)> {
    fn walk(
        parent_id: &str,
        children: &mut Vec<ChildNode>,
        slot_id: &str,
    ) -> Option<(String, usize, UnwrappedSlotInfo)> {
        if let Some(idx) = children.iter().position(|c| match c {
            ChildNode::Slot { id, name, .. } => id == slot_id || name == slot_id,
            _ => false,
        }) {
            let original_node = children.remove(idx);
            let ChildNode::Slot {
                name,
                children: slot_children,
                ..
            } = original_node.clone()
            else {
                return None;
            };
            let first_element_id = slot_children.first().and_then(|c| match c {
                ChildNode::Element(e) => Some(e.id.clone()),
                _ => None,
            });
            for (offset, ch) in slot_children.into_iter().enumerate() {
                children.insert(idx + offset, ch);
            }
            return Some((
                parent_id.to_string(),
                idx,
                UnwrappedSlotInfo {
                    slot_name: name,
                    first_element_id,
                    original_node,
                },
            ));
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if let Some(res) = walk(&pid, &mut el.children, slot_id) {
                        return Some(res);
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if let Some(res) = walk(&pid, children, slot_id) {
                        return Some(res);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if let Some(res) = walk(&pid, &mut root.children, slot_id) {
                return Some(res);
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if let Some(res) = walk(&pid, &mut frame.children, slot_id) {
            return Some(res);
        }
    }
    None
}

fn resolve_container_element_id(doc: &Document, id: &str) -> Option<String> {
    if let Some(comp) = doc.components.iter().find(|c| c.id == id || c.name == id) {
        return comp.render.as_ref().map(|r| r.id.clone());
    }
    find_element_ref(doc, id).map(|e| e.id.clone())
}

fn insert_child_into_instance_slot(
    inst: &mut ElementNode,
    slot_name: &str,
    index: Option<usize>,
    child: ChildNode,
) {
    if let Some(ChildNode::Insert { children, .. }) = inst
        .children
        .iter_mut()
        .find(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
    {
        let pos = index.unwrap_or(children.len()).min(children.len());
        children.insert(pos, child);
        return;
    }
    if slot_name == "children" {
        let pos = index.unwrap_or(inst.children.len()).min(inst.children.len());
        inst.children.insert(pos, child);
        return;
    }
    inst.children.push(ChildNode::Insert {
        id: format!("insert:{}:{slot_name}", inst.id),
        name: slot_name.to_string(),
        children: vec![child],
        span: Span::default(),
    });
}

fn remove_child_from_instance_slot(
    inst: &mut ElementNode,
    slot_name: &str,
    child_id: &str,
) -> Option<(usize, ChildNode)> {
    if let Some(insert_idx) = inst
        .children
        .iter()
        .position(|c| matches!(c, ChildNode::Insert { name, .. } if name == slot_name))
    {
        if let ChildNode::Insert { children, .. } = &mut inst.children[insert_idx] {
            let idx = children
                .iter()
                .position(|c| child_node_matches(c, child_id))?;
            let removed = children.remove(idx);
            if children.is_empty() {
                inst.children.remove(insert_idx);
            }
            return Some((idx, removed));
        }
    }
    if slot_name == "children" {
        let idx = inst
            .children
            .iter()
            .position(|c| child_node_matches(c, child_id))?;
        let removed = inst.children.remove(idx);
        return Some((idx, removed));
    }
    None
}

fn child_node_id(node: &ChildNode) -> &str {
    match node {
        ChildNode::Element(el) => &el.id,
        ChildNode::Text { id, .. }
        | ChildNode::Slot { id, .. }
        | ChildNode::Insert { id, .. } => id,
    }
}

fn child_node_matches(node: &ChildNode, id: &str) -> bool {
    match node {
        ChildNode::Element(el) => element_matches_segment(el, id),
        ChildNode::Text {
            id: tid, name, ..
        } => tid == id || name.as_deref() == Some(id),
        ChildNode::Slot {
            id: sid, name, ..
        }
        | ChildNode::Insert {
            id: sid, name, ..
        } => sid == id || name == id,
    }
}

fn child_contains_id(node: &ChildNode, target_id: &str) -> bool {
    if child_node_matches(node, target_id) {
        return true;
    }
    match node {
        ChildNode::Element(el) => el.children.iter().any(|c| child_contains_id(c, target_id)),
        ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
            children.iter().any(|c| child_contains_id(c, target_id))
        }
        ChildNode::Text { .. } => false,
    }
}

fn node_contains_id(doc: &Document, ancestor_id: &str, descendant_id: &str) -> bool {
    fn walk(children: &[ChildNode], ancestor_id: &str, descendant_id: &str) -> bool {
        for ch in children {
            if child_node_matches(ch, ancestor_id) {
                return child_contains_id(ch, descendant_id);
            }
            match ch {
                ChildNode::Element(el) => {
                    if walk(&el.children, ancestor_id, descendant_id) {
                        return true;
                    }
                }
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    if walk(children, ancestor_id, descendant_id) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if element_matches_segment(root, ancestor_id) {
                return element_in_tree(root, descendant_id);
            }
            if walk(&root.children, ancestor_id, descendant_id) {
                return true;
            }
        }
    }
    for frame in &doc.frames {
        if element_matches_segment(frame, ancestor_id) {
            return element_in_tree(frame, descendant_id);
        }
        if walk(&frame.children, ancestor_id, descendant_id) {
            return true;
        }
    }
    false
}

/// Resolve virtual instance slot targets (`"{instance_id}.{slot_id}"` or `"slot:{instance_id}:{slot_name}"`).
fn resolve_virtual_slot_target(doc: &Document, target_id: &str) -> Option<(String, String)> {
    if let Some(rest) = target_id.strip_prefix("slot:") {
        let (inst_id, slot_name) = rest.split_once(':')?;
        return Some((inst_id.to_string(), slot_name.to_string()));
    }
    let (inst_id, slot_part) = target_id.split_once('.')?;
    if let Some(slot_name) = slot_part.strip_prefix("insert:") {
        return Some((inst_id.to_string(), slot_name.to_string()));
    }
    // Look up the slot_id across document components to resolve its slot name.
    fn find_slot_name_by_id(el: &ElementNode, slot_id: &str) -> Option<String> {
        for ch in &el.children {
            match ch {
                ChildNode::Slot {
                    id, name, children, ..
                } => {
                    if id == slot_id {
                        return Some(name.clone());
                    }
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            if let Some(found) = find_slot_name_by_id(ce, slot_id) {
                                return Some(found);
                            }
                        }
                    }
                }
                ChildNode::Element(ce) => {
                    if let Some(found) = find_slot_name_by_id(ce, slot_id) {
                        return Some(found);
                    }
                }
                ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            if let Some(found) = find_slot_name_by_id(ce, slot_id) {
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
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(slot_name) = find_slot_name_by_id(root, slot_part) {
                return Some((inst_id.to_string(), slot_name));
            }
        }
    }
    None
}

fn take_child_node_by_id(doc: &mut Document, node_id: &str) -> Option<(String, usize, ChildNode)> {
    fn walk(
        parent_id: &str,
        children: &mut Vec<ChildNode>,
        node_id: &str,
    ) -> Option<(String, usize, ChildNode)> {
        if let Some(idx) = children.iter().position(|c| child_node_matches(c, node_id)) {
            let removed = children.remove(idx);
            return Some((parent_id.to_string(), idx, removed));
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if let Some(found) = walk(&pid, &mut el.children, node_id) {
                        return Some(found);
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if let Some(found) = walk(&pid, children, node_id) {
                        return Some(found);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }

    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if let Some(found) = walk(&pid, &mut root.children, node_id) {
                return Some(found);
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if let Some(found) = walk(&pid, &mut frame.children, node_id) {
            return Some(found);
        }
    }
    None
}

fn restore_child_node_at(
    doc: &mut Document,
    parent_id: &str,
    index: usize,
    node: ChildNode,
) -> bool {
    fn walk(
        current_id: &str,
        children: &mut Vec<ChildNode>,
        parent_id: &str,
        index: usize,
        node: &mut Option<ChildNode>,
    ) -> bool {
        if current_id == parent_id {
            if let Some(item) = node.take() {
                let pos = index.min(children.len());
                children.insert(pos, item);
                return true;
            }
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    let pid = el.id.clone();
                    if walk(&pid, &mut el.children, parent_id, index, node) {
                        return true;
                    }
                }
                ChildNode::Slot { id, children, .. } | ChildNode::Insert { id, children, .. } => {
                    let pid = id.clone();
                    if walk(&pid, children, parent_id, index, node) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    let mut slot = Some(node);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            let pid = root.id.clone();
            if walk(&pid, &mut root.children, parent_id, index, &mut slot) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        let pid = frame.id.clone();
        if walk(&pid, &mut frame.children, parent_id, index, &mut slot) {
            return true;
        }
    }
    false
}

fn place_child_node(
    doc: &mut Document,
    target_id: &str,
    position: MovePosition,
    node: ChildNode,
) -> bool {
    // Dropping Inside a top-level Component drops into its render root!
    if position == MovePosition::Inside {
        if let Some(comp) = doc
            .components
            .iter_mut()
            .find(|c| c.id == target_id || c.name == target_id)
        {
            if let Some(ref mut root) = comp.render {
                root.children.push(node);
                return true;
            }
        }
    }

    fn walk(
        children: &mut Vec<ChildNode>,
        target_id: &str,
        position: MovePosition,
        node: &mut Option<ChildNode>,
    ) -> bool {
        if let Some(idx) = children
            .iter()
            .position(|c| child_node_matches(c, target_id))
        {
            match position {
                MovePosition::Before => {
                    if let Some(item) = node.take() {
                        children.insert(idx, item);
                        return true;
                    }
                }
                MovePosition::After => {
                    if let Some(item) = node.take() {
                        children.insert(idx + 1, item);
                        return true;
                    }
                }
                MovePosition::Inside => match &mut children[idx] {
                    ChildNode::Element(el) => {
                        if let Some(item) = node.take() {
                            el.children.push(item);
                            return true;
                        }
                    }
                    ChildNode::Slot { children: inner, .. }
                    | ChildNode::Insert { children: inner, .. } => {
                        if let Some(item) = node.take() {
                            inner.push(item);
                            return true;
                        }
                    }
                    ChildNode::Text { .. } => return false,
                },
            }
        }
        for child in children.iter_mut() {
            match child {
                ChildNode::Element(el) => {
                    if walk(&mut el.children, target_id, position, node) {
                        return true;
                    }
                }
                ChildNode::Slot { children: inner, .. }
                | ChildNode::Insert { children: inner, .. } => {
                    if walk(inner, target_id, position, node) {
                        return true;
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        false
    }

    let mut slot = Some(node);
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if position == MovePosition::Inside && element_matches_segment(root, target_id) {
                if let Some(item) = slot.take() {
                    root.children.push(item);
                    return true;
                }
            }
            if walk(&mut root.children, target_id, position, &mut slot) {
                return true;
            }
        }
    }
    for frame in &mut doc.frames {
        if position == MovePosition::Inside && element_matches_segment(frame, target_id) {
            if let Some(item) = slot.take() {
                frame.children.push(item);
                return true;
            }
        }
        if walk(&mut frame.children, target_id, position, &mut slot) {
            return true;
        }
    }
    false
}

fn rewrite_instance_tags(doc: &mut Document, old_name: &str, new_name: &str) {
    fn walk_el(el: &mut ElementNode, old_name: &str, new_name: &str) {
        if el.namespace.is_none() && el.tag == old_name {
            el.tag = new_name.to_string();
        }
        for child in &mut el.children {
            match child {
                ChildNode::Element(ce) => walk_el(ce, old_name, new_name),
                ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                    for nested in children {
                        if let ChildNode::Element(ce) = nested {
                            walk_el(ce, old_name, new_name);
                        }
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            walk_el(root, old_name, new_name);
        }
    }
    for frame in &mut doc.frames {
        walk_el(frame, old_name, new_name);
    }
}

fn rename_slot_or_insert(
    doc: &mut Document,
    node_id: &str,
    next_name: &str,
) -> Option<(String, String)> {
    fn walk(children: &mut [ChildNode], node_id: &str, next_name: &str) -> Option<(String, String)> {
        for ch in children.iter_mut() {
            match ch {
                ChildNode::Slot {
                    id, name, children, ..
                }
                | ChildNode::Insert {
                    id, name, children, ..
                } => {
                    if id == node_id {
                        let old = std::mem::replace(name, next_name.to_string());
                        return Some((id.clone(), old));
                    }
                    if let Some(res) = walk(children, node_id, next_name) {
                        return Some(res);
                    }
                }
                ChildNode::Element(el) => {
                    if let Some(res) = walk(&mut el.children, node_id, next_name) {
                        return Some(res);
                    }
                }
                ChildNode::Text { .. } => {}
            }
        }
        None
    }
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(res) = walk(&mut root.children, node_id, next_name) {
                return Some(res);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(res) = walk(&mut frame.children, node_id, next_name) {
            return Some(res);
        }
    }
    None
}

fn restamp_style_ids(styles: &mut [StyleBlock], prefix: &str, counter: &mut usize) {
    for st in styles.iter_mut() {
        *counter += 1;
        st.id = format!("{prefix}:s{counter}");
        st.span = Span::default();
        for d in &mut st.declarations {
            *counter += 1;
            d.id = format!("{prefix}:d{counter}");
            d.span = Span::default();
        }
    }
}

fn restamp_element_ids(el: &mut ElementNode, prefix: &str, counter: &mut usize) {
    *counter += 1;
    el.id = format!("{prefix}:e{counter}");
    el.span = Span::default();
    restamp_style_ids(&mut el.styles, prefix, counter);
    for ov in &mut el.overrides {
        *counter += 1;
        ov.id = format!("{prefix}:o{counter}");
        ov.span = Span::default();
        restamp_style_ids(&mut ov.styles, prefix, counter);
    }
    for ch in &mut el.children {
        restamp_child_ids(ch, prefix, counter);
    }
}

fn restamp_child_ids(ch: &mut ChildNode, prefix: &str, counter: &mut usize) {
    match ch {
        ChildNode::Element(el) => restamp_element_ids(el, prefix, counter),
        ChildNode::Text {
            id, styles, span, ..
        } => {
            *counter += 1;
            *id = format!("{prefix}:t{counter}");
            *span = Span::default();
            restamp_style_ids(styles, prefix, counter);
        }
        ChildNode::Slot {
            id, children, span, ..
        } => {
            *counter += 1;
            *id = format!("{prefix}:sl{counter}");
            *span = Span::default();
            for sub in children.iter_mut() {
                restamp_child_ids(sub, prefix, counter);
            }
        }
        ChildNode::Insert {
            id, children, span, ..
        } => {
            *counter += 1;
            *id = format!("{prefix}:in{counter}");
            *span = Span::default();
            for sub in children.iter_mut() {
                restamp_child_ids(sub, prefix, counter);
            }
        }
    }
}

fn collect_used_element_keys(children: &[ChildNode], out: &mut std::collections::BTreeSet<String>) {
    for ch in children {
        match ch {
            ChildNode::Element(el) => {
                if let Some(ref n) = el.name {
                    out.insert(n.clone());
                }
                if let Some((_, Expr::Str(id_str))) = el.args.iter().find(|(k, _)| k == "id") {
                    out.insert(id_str.clone());
                }
                collect_used_element_keys(&el.children, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                collect_used_element_keys(children, out);
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn next_unique_copy_key(base: &str, used: &mut std::collections::BTreeSet<String>) -> String {
    let mut cand = format!("{base}Copy");
    let mut n = 2usize;
    while used.contains(&cand) {
        cand = format!("{base}Copy{n}");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

fn disambiguate_duplicated_element(
    el: &mut ElementNode,
    used: &mut std::collections::BTreeSet<String>,
) {
    if let Some(ref existing_name) = el.name {
        el.name = Some(next_unique_copy_key(existing_name, used));
    }
    if let Some((_, Expr::Str(ref mut id_str))) = el.args.iter_mut().find(|(k, _)| k == "id") {
        *id_str = next_unique_copy_key(id_str, used);
    }
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(sub) => disambiguate_duplicated_element(sub, used),
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for sub in children {
                    if let ChildNode::Element(sub_el) = sub {
                        disambiguate_duplicated_element(sub_el, used);
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn duplicate_child_in_list(children: &mut Vec<ChildNode>, target_id: &str) -> Option<String> {
    if let Some(idx) = children.iter().position(|ch| child_node_id(ch) == target_id) {
        let mut used = std::collections::BTreeSet::new();
        collect_used_element_keys(children, &mut used);
        let mut cloned = children[idx].clone();
        // Give duplicated elements (and their nested descendants + explicit `id:` args)
        // distinct names/ids so override paths and scene-local hold keys never collide.
        if let ChildNode::Element(ref mut el) = cloned {
            disambiguate_duplicated_element(el, &mut used);
        }
        let prefix = format!("dup:{target_id}:{}", children.len());
        let mut counter = 0usize;
        restamp_child_ids(&mut cloned, &prefix, &mut counter);
        let new_id = child_node_id(&cloned).to_string();
        children.insert(idx + 1, cloned);
        return Some(new_id);
    }
    for ch in children.iter_mut() {
        let nested = match ch {
            ChildNode::Element(el) => &mut el.children,
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => children,
            ChildNode::Text { .. } => continue,
        };
        if let Some(new_id) = duplicate_child_in_list(nested, target_id) {
            return Some(new_id);
        }
    }
    None
}

fn duplicate_child_node_in_doc(doc: &mut Document, target_id: &str) -> Option<String> {
    for comp in &mut doc.components {
        if let Some(ref mut root) = comp.render {
            if let Some(new_id) = duplicate_child_in_list(&mut root.children, target_id) {
                return Some(new_id);
            }
        }
    }
    for frame in &mut doc.frames {
        if let Some(new_id) = duplicate_child_in_list(&mut frame.children, target_id) {
            return Some(new_id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_document;
    use crate::serialize::serialize_document;

    #[test]
    fn pseudo_style_duplicate_and_prop_variant_token_ops_roundtrip_algebraic_undo() {
        let src = r#"
target html

public token ink #ffffff

public component Card {
  render div cardRoot {
    button cta {
      style {
        color: var(ink)
      }
      text "Save"
    }
  }
}
"#;
        let mut doc = parse_document(src, "card.pc").expect("parse");
        let original = serialize_document(&doc);
        let cta_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
            ChildNode::Element(el) => el.id.clone(),
            _ => panic!("expected button cta"),
        };

        // 1. Pseudo-style set & invalid-cascade rejection
        assert!(
            apply_mutation_with_inverse(
                &mut doc,
                &MutationOp::SetElementPseudoStyleDecl {
                    element_id: cta_id.clone(),
                    variant_combo: Vec::new(),
                    pseudo: ".evil > span".to_string(),
                    property: "color".to_string(),
                    value: Expr::HexColor("#ff0000".to_string()),
                },
            )
            .is_none(),
            "cascade pseudo selector must be rejected"
        );
        let inv_pseudo = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetElementPseudoStyleDecl {
                element_id: cta_id.clone(),
                variant_combo: Vec::new(),
                pseudo: ":hover".to_string(),
                property: "background".to_string(),
                value: Expr::HexColor("#4f46e5".to_string()),
            },
        )
        .expect("set :hover");
        assert!(serialize_document(&doc).contains("style \":hover\""));

        // 2. DuplicateNode on child element
        let inv_dup = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::DuplicateNode {
                node_id: cta_id.clone(),
            },
        )
        .expect("duplicate cta");
        assert!(serialize_document(&doc).contains("ctaCopy"));

        // 3. AddProp, AddVariant (boolean + exclusive), AddToken
        let inv_prop = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::AddProp {
                component: "Card".to_string(),
                name: "title".to_string(),
                prop_type: None,
                default: Some(Expr::Str("Hello".to_string())),
            },
        )
        .expect("AddProp");
        let inv_var = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::AddVariant {
                component: "Card".to_string(),
                name: "tone".to_string(),
                states: vec!["neutral".to_string(), "accent".to_string()],
            },
        )
        .expect("AddVariant");
        let inv_tok = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::AddToken {
                name: "accent".to_string(),
                is_public: true,
                value: Expr::HexColor("#6366f1".to_string()),
            },
        )
        .expect("AddToken");

        let mid = serialize_document(&doc);
        assert!(mid.contains("prop title = \"Hello\""), "{mid}");
        assert!(mid.contains("variant tone = neutral | accent"), "{mid}");
        assert!(mid.contains("public token accent = #6366f1"), "{mid}");

        // Undo everything in reverse order -> byte-identical original!
        apply_mutation_with_inverse(&mut doc, &inv_tok).expect("undo token");
        apply_mutation_with_inverse(&mut doc, &inv_var).expect("undo variant");
        apply_mutation_with_inverse(&mut doc, &inv_prop).expect("undo prop");
        apply_mutation_with_inverse(&mut doc, &inv_dup).expect("undo dup");
        apply_mutation_with_inverse(&mut doc, &inv_pseudo).expect("undo pseudo");
        assert_eq!(serialize_document(&doc), original);
    }

    #[test]
    fn text_node_style_mutation_and_style_extends_round_trip() {
        let src = r#"target html

public style HeadingH2 {
    font-family: "Inter"
    font-size: 24px
    font-weight: 700
    line-height: 1.2
}

public component Hero {
    render div {
        text headline "Hello World"
    }
}
"#;
        let mut doc = parse_document(src, "hero.pc").expect("parse");
        let original = serialize_document(&doc);

        let text_id = match &doc.components[0].render.as_ref().unwrap().children[0] {
            ChildNode::Text { id, .. } => id.clone(),
            other => panic!("expected text node, got {other:?}"),
        };

        // 1. Apply a reusable Text Style mixin directly onto the `text` node
        let inv_ext = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetStyleExtends {
                element_id: text_id.clone(),
                variant_combo: Vec::new(),
                mixins: vec!["HeadingH2".to_string()],
            },
        )
        .expect("set style extends on text node");

        // 2. Add a local override declaration (`line-clamp: 2`) on the `text` node
        let inv_decl = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetElementStyleDecl {
                element_id: text_id.clone(),
                variant_combo: Vec::new(),
                property: "line-clamp".to_string(),
                value: Expr::Number(2.0),
            },
        )
        .expect("set style decl on text node");

        let mid = serialize_document(&doc);
        assert!(mid.contains("style extends HeadingH2"), "{mid}");
        assert!(mid.contains("line-clamp: 2"), "{mid}");

        // 3. Undo both mutations -> returns cleanly to original AST without empty style block
        apply_mutation_with_inverse(&mut doc, &inv_decl).expect("undo decl");
        apply_mutation_with_inverse(&mut doc, &inv_ext).expect("undo extends");
        assert_eq!(serialize_document(&doc), original);

        // 4. Create a brand-new reusable Text Style mixin + apply it, then undo both!
        let inv_new_style = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::AddStyleMixin {
                name: "CaptionSmall".to_string(),
                is_public: true,
                declarations: vec![
                    (
                        "font-size".to_string(),
                        Expr::Measurement {
                            value: 12.0,
                            unit: "px".to_string(),
                        },
                    ),
                    ("font-weight".to_string(), Expr::Number(500.0)),
                ],
            },
        )
        .expect("AddStyleMixin");
        let inv_apply_new = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetStyleExtends {
                element_id: text_id,
                variant_combo: Vec::new(),
                mixins: vec!["CaptionSmall".to_string()],
            },
        )
        .expect("apply new style mixin");
        let with_new = serialize_document(&doc);
        assert!(with_new.contains("public style CaptionSmall"), "{with_new}");
        assert!(with_new.contains("style extends CaptionSmall"), "{with_new}");

        apply_mutation_with_inverse(&mut doc, &inv_apply_new).expect("undo apply new");
        apply_mutation_with_inverse(&mut doc, &inv_new_style).expect("undo add style mixin");
        assert_eq!(serialize_document(&doc), original);
    }

    #[test]
    fn override_mutation_ops_roundtrip_algebraic_undo_and_prune_empty_blocks() {
        let src = r##"
target html

public component HeroCard {
    variant hovered
    render article root {
        div body {
            h2 heading {
                style {
                    color: #ffffff
                }
                text "Title"
            }
        }
    }
}

HeroCard()
"##;
        let mut doc = parse_document(src, "card.pc").expect("parse");
        let original = serialize_document(&doc);
        let inst_id = doc.frames[0].id.clone();

        // 1. Set base override style on `body.heading`
        let inv_style = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetOverrideStyleDecl {
                instance_id: inst_id.clone(),
                path: vec!["body".into(), "heading".into()],
                variant_combo: Vec::new(),
                property: "color".into(),
                value: Expr::HexColor("#ff4488".into()),
            },
        )
        .expect("SetOverrideStyleDecl");

        // 2. Set variant-scoped override style + override attr + override variants
        let inv_var_style = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetOverrideStyleDecl {
                instance_id: inst_id.clone(),
                path: vec!["body".into(), "heading".into()],
                variant_combo: vec!["hovered".into()],
                property: "opacity".into(),
                value: Expr::Number(0.8),
            },
        )
        .expect("SetOverrideStyleDecl variant");
        let inv_attr = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetOverrideAttr {
                instance_id: inst_id.clone(),
                path: vec!["body".into(), "heading".into()],
                attr: "data-role".into(),
                value: Expr::Str("featured".into()),
            },
        )
        .expect("SetOverrideAttr");
        let inv_variants = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetOverrideVariants {
                instance_id: inst_id.clone(),
                path: vec!["body".into(), "heading".into()],
                variants: vec!["hovered".into()],
            },
        )
        .expect("SetOverrideVariants");

        let mid = serialize_document(&doc);
        assert!(mid.contains("override body.heading"), "{mid}");
        assert!(mid.contains("#ff4488"), "{mid}");
        assert!(mid.contains("style variant hovered"), "{mid}");
        assert!(mid.contains("variant hovered"), "{mid}");

        // 3. Undo all 4 ops in reverse -> exact original document with zero empty override shells!
        apply_mutation_with_inverse(&mut doc, &inv_variants).expect("undo variants");
        apply_mutation_with_inverse(&mut doc, &inv_attr).expect("undo attr");
        apply_mutation_with_inverse(&mut doc, &inv_var_style).expect("undo var style");
        apply_mutation_with_inverse(&mut doc, &inv_style).expect("undo style");
        assert!(doc.frames[0].overrides.is_empty(), "empty override must be pruned");
        assert_eq!(serialize_document(&doc), original);
    }

    #[test]
    fn set_element_tag_swaps_container_layout_and_roundtrips_inverse() {
        let src = r#"target swiftui

public component Card {
  render VStack {
    style {
      padding: 16px
      gap: 8px
    }
    Text {
      text "Hello"
    }
  }
}
"#;
        let mut doc = parse_document(src, "card.pc").expect("parse");
        let original = serialize_document(&doc);
        let root_id = doc.components[0].render.as_ref().unwrap().id.clone();
        let inv = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetElementTag {
                element_id: root_id.clone(),
                tag: "HStack".to_string(),
            },
        )
        .expect("setElementTag");
        let swapped = serialize_document(&doc);
        assert!(swapped.contains("render HStack {"), "{swapped}");
        assert!(swapped.contains("padding: 16px"), "{swapped}");
        assert!(swapped.contains("text \"Hello\""), "{swapped}");

        // Reject invalid / empty tag identifiers cleanly.
        assert!(apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetElementTag {
                element_id: root_id,
                tag: "bad tag!".to_string(),
            },
        )
        .is_none());

        apply_mutation_with_inverse(&mut doc, &inv).expect("undo setElementTag");
        assert_eq!(serialize_document(&doc), original);
    }

    #[test]
    fn blend_prop_and_stop_mutations_roundtrip_algebraic_inverse() {
        let src = r#"
target html

public component PulseCard {
  variant peak

  blend time pulse {
    duration: 2s
    loop: infinite
    0% -> *
    50% -> peak with easeOut
    100% -> *
  }

  render div root {
    style { opacity: 0.5 }
    style variant peak { opacity: 1 }
  }
}
"#;
        let mut doc = parse_document(src, "pulse.pc").expect("parse");
        let original = serialize_document(&doc);

        // 1. SetBlendProp (`loop: pingpong`) + inverse undo
        let inv_loop = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::SetBlendProp {
                component: "PulseCard".to_string(),
                blend_index: 0,
                property: "loop".to_string(),
                value: Some(Expr::Keyword("pingpong".to_string())),
            },
        )
        .expect("setBlendProp");
        assert!(serialize_document(&doc).contains("loop: pingpong"));
        apply_mutation_with_inverse(&mut doc, &inv_loop).expect("undo setBlendProp");
        assert_eq!(serialize_document(&doc), original);

        // 2. RetimeBlendStop (`50% -> 72%`) preserves `with easeOut` + exact inverse undo!
        let inv_retime = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::RetimeBlendStop {
                component: "PulseCard".to_string(),
                blend_index: 0,
                stop_index: 1,
                at: Expr::Measurement {
                    value: 72.0,
                    unit: "%".to_string(),
                },
            },
        )
        .expect("retime stop");
        assert!(
            serialize_document(&doc).contains("72% -> peak with easeOut"),
            "RetimeBlendStop must preserve inline easing"
        );
        apply_mutation_with_inverse(&mut doc, &inv_retime).expect("undo retime");
        assert_eq!(serialize_document(&doc), original);

        // 2b. RemoveBlendStop + exact-index restore inverse!
        let inv_rm = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::RemoveBlendStop {
                component: "PulseCard".to_string(),
                blend_index: 0,
                stop_index: 1,
            },
        )
        .expect("remove stop");
        assert!(!serialize_document(&doc).contains("50% -> peak"));
        apply_mutation_with_inverse(&mut doc, &inv_rm).expect("undo remove at exact index");
        assert_eq!(serialize_document(&doc), original);

        // 3. Insert new stop (`30% -> beat30`) + inverse remove
        let inv_add = apply_mutation_with_inverse(
            &mut doc,
            &MutationOp::UpsertBlendStop {
                component: "PulseCard".to_string(),
                blend_index: 0,
                stop_index: None,
                insert_at: None,
                at: Expr::Measurement {
                    value: 30.0,
                    unit: "%".to_string(),
                },
                state: "beat30".to_string(),
                easing: None,
            },
        )
        .expect("insert stop");
        let added = serialize_document(&doc);
        assert!(added.contains("variant beat30"));
        assert!(added.contains("30% -> beat30"));
        apply_mutation_with_inverse(&mut doc, &inv_add).expect("undo insert");
        assert!(!serialize_document(&doc).contains("30% -> beat30"));
    }

    #[test]
    fn upsert_component_source_has_disjoint_field_paths_and_algebraic_undo() {
        let initial = r#"target html
public component Shell {
  render div root { text "Shell" }
}
"#;
        let mut doc = parse_document(initial, "playground.pc").expect("parse");

        let op_a = MutationOp::UpsertComponentSource {
            name: "CardA".to_string(),
            source: "public component CardA { prop title: string = \"A\" render div root { text title } }".to_string(),
        };
        let op_b = MutationOp::UpsertComponentSource {
            name: "CardB".to_string(),
            source: "public component CardB { prop title: string = \"B\" render div root { text title } }".to_string(),
        };

        // Disjoint FieldPath segments -> commutative merge inside the exact same .pc file!
        assert_eq!(op_a.address_segments(), vec!["component", "CardA"]);
        assert_eq!(op_b.address_segments(), vec!["component", "CardB"]);
        assert_ne!(op_a.address_segments(), op_b.address_segments());

        let inv_a = apply_mutation_with_inverse(&mut doc, &op_a).expect("upsert A");
        let inv_b = apply_mutation_with_inverse(&mut doc, &op_b).expect("upsert B");
        assert_eq!(doc.components.len(), 3);
        assert!(serialize_document(&doc).contains("component CardA"));
        assert!(serialize_document(&doc).contains("component CardB"));

        // Replace CardA in-place and undo/redo cleanly without disturbing Shell or CardB!
        let op_a2 = MutationOp::UpsertComponentSource {
            name: "CardA".to_string(),
            source: "public component CardA { prop title: string = \"A2\" render div root { text title } }".to_string(),
        };
        let inv_a2 = apply_mutation_with_inverse(&mut doc, &op_a2).expect("replace A");
        assert!(serialize_document(&doc).contains("\"A2\""));
        let redo_a2 = apply_mutation_with_inverse(&mut doc, &inv_a2).expect("undo replace A");
        assert!(serialize_document(&doc).contains("\"A\""));
        assert!(!serialize_document(&doc).contains("\"A2\""));
        apply_mutation_with_inverse(&mut doc, &redo_a2).expect("redo replace A");
        assert!(serialize_document(&doc).contains("\"A2\""));

        // Undo original inserts of CardB and CardA -> back to original Shell only!
        apply_mutation_with_inverse(&mut doc, &inv_b).expect("undo B");
        apply_mutation_with_inverse(&mut doc, &inv_a).expect("undo A");
        assert_eq!(doc.components.len(), 1);
        assert_eq!(doc.components[0].name, "Shell");
    }
}
