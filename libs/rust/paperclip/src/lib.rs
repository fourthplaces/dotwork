//! `paperclip`: Target-agnostic Paperclip (`.pc`) parser, serializer, collaborative AST
//! mutator, multi-file semantic graph, pluggable [`TargetSchema`] validator, and HTML/CSS/React
//! lowerer.
//!
//! `paperclip` has zero renderer-specific dependencies (`serde` + `serde_json` only). Custom
//! targets — such as `dotwork/skin` and `dotwork/brushwork` in `dotwork-paperclip`, or any
//! third-party / game-engine / shader renderer — register a [`TargetSchema`] (in Rust or JSON)
//! and lower directly from [`PcGraph`].

#![forbid(unsafe_code)]

pub mod ast;
pub mod css;
pub mod mutate;
pub mod parser;
pub mod schema;
pub mod semantic;
pub mod serialize;

pub use ast::{
    expr_to_json_value, BlendDecl, BlendStopDecl, CallArg, ChildNode, ComponentDecl, Decl,
    DocAnnotation, DocComment, Document, ElementNode, Expr, ImportDecl, NamespaceDecl,
    OverrideNode, PropDecl, PropNamespaceDecl, RefPath, ScriptDecl, Span, StyleBlock, TokenDecl,
    TransitionDecl, TriggerAtom, TriggerDecl, VariantDecl, VariantKind,
};
pub use css::{
    emit_html_preview, emit_react_tsx, lower_html_css, CssRule, FrameBounds, HtmlCssOutput,
    HtmlNode,
};
pub use mutate::{apply_mutation, MutationOp};
pub use parser::{parse_document, ParseError};
pub use schema::{
    html_target_schema, validate_graph, Diagnostic, DiagnosticSeverity, ElementSchema,
    TargetSchema, TargetSchemaRegistry, TriggerSchema,
};
pub use semantic::{FileLoader, FsFileLoader, MemoryFileLoader, PcGraph};
pub use serialize::serialize_document;
