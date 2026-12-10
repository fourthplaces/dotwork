//! Pure, target-agnostic algebraic 3-way AST merge for parallel multiplayer & same-file agents.
//!
//! Covers EVERY top-level `Document` section (`target`, `imports`, `namespaces`, `types`, `tokens`,
//! `fonts`, `variants`, `token_variants`, `styles`, `triggers`, `transitions`, `components`,
//! `frames`, `lint_allows`) down to individual CSS declarations, nested style blocks, component
//! instance overrides, text value vs. styles, slot fallback children, and reorder-preserving
//! element trees.

use serde::{Deserialize, Serialize};

use crate::ast::*;
mod align;
mod doc;
mod element;
mod order;
mod style;
#[cfg(test)]
mod tests;

use doc::*;
use element::{merge_components_3way, merge_frames_3way};
pub use element::merge_component_3way;
use order::merge_named_items;
use style::merge_style_blocks_3way;

// ═════════════════════════════════════════════════════════════════════════════
// 1. Public Merge Result & Conflict Types
// ═════════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMergeConflict {
    pub symbol_kind: String, // "import" | "token" | "token_override" | "type" | "style" | "style_decl" | "component" | "override" | "element" | "text" | "reorder" | "frame"
    pub symbol_name: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DocumentMergeResult {
    pub merged: Document,
    pub conflicts: Vec<DocumentMergeConflict>,
}

/// Pure, target-agnostic 3-way AST merge for two parallel edits (`left` = Designer / HEAD,
/// `right` = External Agent / AI Worker / Peer) to the SAME `.pc` file relative to their
/// common ancestor (`base`).
///
/// Guarantees:
/// - **Identity:** `merge(base, base, x) == x` and `merge(base, x, base) == x`.
/// - **Idempotence:** `merge(base, x, x) == x` with 0 conflicts.
/// - **Disjoint convergence:** Concurrent edits across tokens, theme overrides, contracts (`types`),
///   mixins (`styles`), triggers, transitions, namespaces, components, sibling elements, component
///   overrides, and individual CSS properties on the same element merge with **0 conflicts**.
/// - **Reorder preservation:** A designer reordering children while a peer edits a child's styles
///   preserves BOTH the new order AND the peer's style edits.
/// - **Human-safe conflict resolution:** Same-property collisions resolve deterministically in
///   favor of `left` while emitting an exact path-scoped [`DocumentMergeConflict`].
pub fn merge_pc_documents(base: &Document, left: &Document, right: &Document) -> DocumentMergeResult {
    let mut merged = base.clone();
    let mut conflicts = Vec::new();

    // 1. Target header
    if left.target != base.target && right.target != base.target && left.target != right.target {
        conflicts.push(DocumentMergeConflict {
            symbol_kind: "target".to_string(),
            symbol_name: "target".to_string(),
            reason: format!(
                "Both Takes changed target header (`{:?}` vs `{:?}`)",
                left.target, right.target
            ),
        });
        merged.target = left.target.clone();
    } else if right.target != base.target {
        merged.target = right.target.clone();
    } else {
        merged.target = left.target.clone();
    }

    // 2. Imports (keyed by namespace)
    merged.imports = merge_named_items(
        &base.imports,
        &left.imports,
        &right.imports,
        |i| i.namespace.clone(),
        |i| format!("{}:{}", i.namespace, i.path),
        "import",
        &mut conflicts,
    );

    // 3. Recursive Namespaces (`public namespace brand { ... }`)
    merged.namespaces = merge_namespaces_3way(
        &base.namespaces,
        &left.namespaces,
        &right.namespaces,
        "",
        &mut conflicts,
    );

    // 4. Contract / Type declarations (`public type CardProps = ...`)
    merged.types = merge_named_items(
        &base.types,
        &left.types,
        &right.types,
        |t| t.name.clone(),
        type_fp,
        "type",
        &mut conflicts,
    );

    // 5. Tokens (keyed by token name)
    merged.tokens = merge_named_items(
        &base.tokens,
        &left.tokens,
        &right.tokens,
        |t| t.name.clone(),
        token_fp,
        "token",
        &mut conflicts,
    );

    // 6. Fonts (keyed by font name)
    merged.fonts = merge_named_items(
        &base.fonts,
        &left.fonts,
        &right.fonts,
        |f| f.name.clone(),
        font_fp,
        "font",
        &mut conflicts,
    );

    // 7. Document-level theme variants (`public variant dark`)
    merged.variants = merge_named_items(
        &base.variants,
        &left.variants,
        &right.variants,
        |v| v.name.clone(),
        doc_variant_fp,
        "doc_variant",
        &mut conflicts,
    );

    // 8. Token variant override blocks (`token variant dark { surface: ..., accent: ... }`)
    //    Merged down to individual token overrides so two editors modifying `dark.surface`
    //    and `dark.accent` converge with ZERO conflicts!
    merged.token_variants = merge_token_variants_3way(
        &base.token_variants,
        &left.token_variants,
        &right.token_variants,
        "",
        &mut conflicts,
    );

    // 9. Top-level Style mixins (`public style cardShell { ... }`) — declaration + nested_styles 3-way merge!
    merged.styles = merge_style_blocks_3way(
        "doc",
        &base.styles,
        &left.styles,
        &right.styles,
        &mut conflicts,
    );

    // 10. Media/selector triggers (`trigger sm { ... }`)
    merged.triggers = merge_named_items(
        &base.triggers,
        &left.triggers,
        &right.triggers,
        |t| t.name.clone(),
        trigger_fp,
        "trigger",
        &mut conflicts,
    );

    // 11. Named reusable transitions (`public transition galleryFade { ... }`)
    merged.transitions = merge_named_items(
        &base.transitions,
        &left.transitions,
        &right.transitions,
        |t| t.name.clone(),
        named_transition_fp,
        "named_transition",
        &mut conflicts,
    );

    // 12. Components (keyed by component name, with recursive element + style-property + override 3-way merge!)
    merged.components = merge_components_3way(
        &base.components,
        &left.components,
        &right.components,
        base,
        &mut conflicts,
    );

    // 13. Top-level canvas frames (recursive element-level 3-way merge!)
    merged.frames = merge_frames_3way(
        &base.frames,
        &left.frames,
        &right.frames,
        &mut conflicts,
    );

    // 14. Lint allow directives (`// pc-allow(...): ...`)
    merged.lint_allows = merge_named_items(
        &base.lint_allows,
        &left.lint_allows,
        &right.lint_allows,
        |a| format!("{}:{}:{}", a.target_id.as_deref().unwrap_or(""), a.rules.join(","), a.line),
        |a| format!("{:?}:{}:{:?}", a.rules, a.reason, a.target_id),
        "lint_allow",
        &mut conflicts,
    );

    DocumentMergeResult { merged, conflicts }
}

