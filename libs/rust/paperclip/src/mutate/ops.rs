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

