//! Granular, target-agnostic, algebraically invertible AST mutations keyed by canonical
//! hierarchical field paths so collaborative human/AI sessions, MCP tools, and Designer UI edits
//! reconcile cleanly, auto-merge disjoint paths, and support per-actor Undo without clobbering
//! peer work.

mod apply;
mod components;
mod elements;
mod ops;
mod styles;
mod tree;

#[cfg(test)]
mod tests;

pub use apply::{apply_mutation, apply_mutation_with_inverse};
pub use ops::{MovePosition, MutationOp};
