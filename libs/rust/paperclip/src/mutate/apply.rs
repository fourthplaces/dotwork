use crate::ast::Document;

use super::components::apply_component_mutation;
use super::elements::apply_element_mutation;
use super::ops::MutationOp;
use super::styles::apply_style_mutation;

/// Apply a single mutation to a [`Document`]. Returns `true` if a node was updated.
pub fn apply_mutation(doc: &mut Document, op: &MutationOp) -> bool {
    apply_mutation_with_inverse(doc, op).is_some()
}

/// Apply a single mutation to a [`Document`] and return its exact inverse [`MutationOp`].
/// Applying the returned inverse restores the exact prior AST state.
pub fn apply_mutation_with_inverse(doc: &mut Document, op: &MutationOp) -> Option<MutationOp> {
    match op {
        MutationOp::SetElementStyleDecl { .. }
        | MutationOp::SetElementStyleSubKey { .. }
        | MutationOp::RemoveElementStyleSubKey { .. }
        | MutationOp::RemoveElementStyleDecl { .. }
        | MutationOp::SetOverrideStyleDecl { .. }
        | MutationOp::RemoveOverrideStyleDecl { .. }
        | MutationOp::SetOverrideAttr { .. }
        | MutationOp::RemoveOverrideAttr { .. }
        | MutationOp::SetOverrideVariants { .. }
        | MutationOp::SetStyleExtends { .. }
        | MutationOp::SetElementPseudoStyleDecl { .. }
        | MutationOp::RemoveElementPseudoStyleDecl { .. }
        | MutationOp::SetSlotStyleDecl { .. }
        | MutationOp::RemoveSlotStyleDecl { .. }
        | MutationOp::SetNodeGlobalStyleDecl { .. }
        | MutationOp::RemoveNodeGlobalStyleDecl { .. }
        | MutationOp::SetStyleMixinNestedDecl { .. }
        | MutationOp::RemoveStyleMixinNestedDecl { .. }
        | MutationOp::AddStyleMixin { .. }
        | MutationOp::RemoveStyleMixin { .. }
        | MutationOp::RestoreStyleMixin { .. } => apply_style_mutation(doc, op),

        MutationOp::SetElementTag { .. }
        | MutationOp::SetElementArg { .. }
        | MutationOp::RemoveElementArg { .. }
        | MutationOp::SetFrameBounds { .. }
        | MutationOp::RemoveFrameBounds { .. }
        | MutationOp::SetTextValue { .. }
        | MutationOp::InsertChildElement { .. }
        | MutationOp::RemoveChildElement { .. }
        | MutationOp::ConvertToSlot { .. }
        | MutationOp::UnwrapSlot { .. }
        | MutationOp::AddSlot { .. }
        | MutationOp::RemoveSlot { .. }
        | MutationOp::InsertIntoSlot { .. }
        | MutationOp::OverrideSlot { .. }
        | MutationOp::RemoveFromSlot { .. }
        | MutationOp::MoveNode { .. }
        | MutationOp::RestoreChildNode { .. }
        | MutationOp::RenameNode { .. }
        | MutationOp::DeleteNode { .. }
        | MutationOp::DuplicateNode { .. } => apply_element_mutation(doc, op),

        MutationOp::SetPropDefault { .. }
        | MutationOp::SetPropDefaultSubKey { .. }
        | MutationOp::ClearPropDefault { .. }
        | MutationOp::SetToken { .. }
        | MutationOp::CreateComponent { .. }
        | MutationOp::RemoveComponent { .. }
        | MutationOp::RestoreComponent { .. }
        | MutationOp::UpsertComponentSource { .. }
        | MutationOp::ConvertToComponent { .. }
        | MutationOp::RevertConvertedComponent { .. }
        | MutationOp::DetachInstance { .. }
        | MutationOp::RestoreDetachedInstance { .. }
        | MutationOp::EnsureImport { .. }
        | MutationOp::RemoveImport { .. }
        | MutationOp::AddProp { .. }
        | MutationOp::RemoveProp { .. }
        | MutationOp::AddVariant { .. }
        | MutationOp::RemoveVariant { .. }
        | MutationOp::AddToken { .. }
        | MutationOp::RemoveToken { .. }
        | MutationOp::SetBlendProp { .. }
        | MutationOp::UpsertBlendStop { .. }
        | MutationOp::RetimeBlendStop { .. }
        | MutationOp::RemoveBlendStop { .. } => apply_component_mutation(doc, op),
    }
}
