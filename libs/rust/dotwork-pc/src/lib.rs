//! `dotwork-pc`: Target-agnostic Paperclip (`.pc`) parser, serializer, collaborative AST
//! mutator, multi-file semantic graph, and three honest target lowerers:
//!
//! - `target html` (`css.rs`): explicit zero-cascade scoped DOM + CSS (with Grid `[line-name]`,
//!   `calc(...)`, `:hover`/`@media` triggers, physical spring `linear(...)` easings, and
//!   `animation-timeline: scroll()` blends) + React/TSX codegen + HTML preview.
//! - `target dotwork/skin` (`skin.rs`): canonical `dotwork.skin/v1` IR (validated via
//!   `dotwork_core` + `dotwork_schema`) + reverse `skin_to_pc` emitter.
//! - `target dotwork/brushwork` (`book.rs`): canonical `dotwork_schema::book::BookDocument`
//!   with normalized cast entities, multi-form variants, 3D spheres/landscapes/flows/arrows,
//!   `Scene extends` inheritance, backplates, and `Enter / Change / Exit` transitions.

#![forbid(unsafe_code)]

pub mod ast;
pub mod book;
pub mod css;
pub mod mutate;
pub mod parser;
pub mod schema;
pub mod semantic;
pub mod serialize;
pub mod skin;

pub use ast::{
    BlendDecl, BlendStopDecl, CallArg, ChildNode, ComponentDecl, Decl, DocAnnotation, DocComment,
    Document, ElementNode, Expr, ImportDecl, NamespaceDecl, OverrideNode, PropDecl,
    PropNamespaceDecl, RefPath, ScriptDecl, Span, StyleBlock, TokenDecl, TransitionDecl,
    TriggerAtom, TriggerDecl, VariantDecl, VariantKind,
};
pub use book::{lower_book, lower_book_with_paintings};
pub use css::{
    emit_html_preview, emit_react_tsx, lower_html_css, CssRule, FrameBounds, HtmlCssOutput,
    HtmlNode,
};
pub use mutate::{apply_mutation, MutationOp};
pub use parser::{parse_document, ParseError};
pub use schema::{
    brushwork_target_schema, html_target_schema, skin_target_schema, validate_graph, Diagnostic,
    DiagnosticSeverity, ElementSchema, TargetSchema, TargetSchemaRegistry, TriggerSchema,
};
pub use semantic::{FileLoader, FsFileLoader, MemoryFileLoader, PcGraph};
pub use serialize::serialize_document;
pub use skin::{lower_skin, prepare_virtual_skin_entries, skin_to_pc};
