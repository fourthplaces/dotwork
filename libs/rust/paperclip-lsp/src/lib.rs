//! `paperclip-lsp`: Language Server Protocol (LSP) server (`pc-lsp`) for Paperclip v2 (`.pc`) files.
//!
//! Provides zero-bloat stdio JSON-RPC 2.0 IDE support for VS Code, Cursor, Zed, and Neovim:
//! - Live parse + multi-file semantic diagnostics (`textDocument/publishDiagnostics`)
//! - Context-aware completions (`var(alias.tok)`, `extends` mixins, component props/variants, CSS)
//! - Inline color swatches (`documentColor` & `colorPresentation`) for hex, rgba, and resolved token refs
//! - Hover cards (resolved tokens, component props/variants, style mixins)
//! - Go-to-definition (imported `.pc` files, tokens, mixins, components, variants, triggers)
//! - Cross-file symbol rename (`prepareRename` & `rename`)
//! - Canonical formatting matching `pc-fmt` (`textDocument/formatting`)
//! - Hierarchical document symbols (`textDocument/documentSymbol`)
//! - Dotwork Studio CodeLenses (`"Open in Dotwork Studio"`, `"Preview Variants"`)

#![forbid(unsafe_code)]

pub mod actions;
pub mod colors;
pub mod completion;
pub mod diagnostics;
pub mod navigation;
pub mod protocol;
pub mod server;
pub mod studio_bridge;
pub mod symbols;
pub mod text_index;
pub mod workspace;

pub use server::LspServer;
