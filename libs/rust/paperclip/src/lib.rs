//! `paperclip`: 100% target-agnostic Paperclip (`.pc`) language frontend — AST, parser,
//! serializer, collaborative AST mutator, multi-file semantic graph, and pluggable
//! [`TargetSchema`] validator.
//!
//! `paperclip` knows **nothing** about HTML, CSS, React, or any specific renderer (`serde` +
//! `serde_json` only). Every output format — `paperclip-html` (`target html`),
//! `dotwork-paperclip` (`dotwork/skin`, `dotwork/brushwork`), or any third-party renderer —
//! plugs in cleanly as an external target adapter.

#![forbid(unsafe_code)]

pub mod ast;
pub mod mutate;
pub mod parser;
pub mod schema;
pub mod semantic;
pub mod serialize;

pub use ast::{
    expr_to_json_value, expr_to_seconds, BlendDecl, BlendStopDecl, CallArg, ChildNode,
    ComponentDecl, Decl, DocAnnotation, DocComment, Document, ElementNode, Expr, ImportDecl,
    NamespaceDecl, OverrideNode, PcFileKind, PropDecl, PropNamespaceDecl, RefPath, ScriptDecl,
    Span, StyleBlock, TokenDecl, TransitionDecl, TriggerAtom, TriggerDecl, VariantDecl,
    VariantKind,
};
pub use mutate::{apply_mutation, apply_mutation_with_inverse, MutationOp};
pub use parser::{parse_document, ParseError};
pub use schema::{
    validate_graph, Diagnostic, DiagnosticSeverity, ElementSchema, TargetSchema,
    TargetSchemaRegistry, TriggerSchema,
};
pub use semantic::{FileLoader, FsFileLoader, MemoryFileLoader, PcGraph};
pub use serialize::serialize_document;
