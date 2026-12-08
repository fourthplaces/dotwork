//! `dotwork-studio`: the stateful half of the Dotwork editor core, shared by the Dotwork macOS app
//! (through dotwork-ffi), the Dotwork Web Designer (through dotwork-wasm) and the `dotwork` CLI.
//! See docs/unified-engine-and-designers-plan.md, section 4.3, and docs/studio-host-and-swift-ffi.md
//! for the workspace and project store.
//!
//! - [`BoardSession`] owns a board's pages, its [`CanvasSession`]s, the selection, the [`ActivityLog`]
//!   and the undo/redo stack, and writes the `.dotwork-board` file as the app does, only over the
//!   revision it read.
//! - [`CanvasSession`] owns one canvas: its look, base dial values, the [`dotwork_runtime::eval::StateRun`],
//!   locks, the designer's held dials with Claude's deferred sets, logs, takes and candidate sweeps.
//! - [`EditOrigin`] says who made an edit: undo names Claude's edits `"<Action> by Claude"`.
//! - [`catalog`] is the one list of commands (Dotwork's 28, the web studio's 11 and the 5
//!   workspace commands); [`BoardSession::dispatch`], [`BoardSession::execute_studio`] and
//!   [`Studio::call`] answer them, returning [`CommandEffect`]s for what only a host can do (open a
//!   window, capture pixels, rebuild a renderer).
//! - [`WorkspaceHost`] lists, opens, creates and compiles projects through a [`ProjectStore`]: five
//!   methods, with [`MemoryStore`] everywhere and `FileSystemStore` (OS file locks, atomic renames,
//!   content-addressed blobs) on native targets only, so the wasm build has no filesystem code.
//!   `workspace.open` decodes what it opens into a typed [`OpenedProject`] (a board, a look, a
//!   Brushwork book, an authored skin folder, a `.dotwork`), which [`Studio`] keeps.
//!   `workspace.compile` remixes a `.dotwork`, or builds a skin folder through the compiler's skin
//!   route with every file read through the store.
//! - [`project`]: the typed projects and the two services a host injects for `.dotwork` files, a
//!   [`DotworkLoader`] and a [`CompileService`]. The portable [`JsonDotworkLoader`] is the default;
//!   native builds get dotwork-export's (`native::ExportLoader`, `native::ExportCompiler`, ZIP
//!   bundles and the remix compiler) from [`WorkspaceHost::local`] or
//!   `WorkspaceHost::with_native_export`. wasm builds never link dotwork-export through this crate.
//!   Both loaders read a progressive `.dotwork` (a JSON manifest with its chunks in a sibling
//!   `<name>.assets` folder) through the store with [`StoreChunks`], verifying every chunk.
//!
//! Raw JSON is `serde_json::Value` throughout. Nothing here reads the wall clock directly: a session
//! takes a [`Clock`], so tests and replays are deterministic.

#![forbid(unsafe_code)]

mod ids;
mod sha256;
mod undo;

#[cfg(not(target_arch = "wasm32"))]
mod fs_store;

pub mod activity;
pub mod board;
pub mod canvas;
pub mod catalog;
pub mod clock;
pub mod commands;
pub mod error;
#[cfg(not(target_arch = "wasm32"))]
pub mod native;
pub mod origin;
pub mod project;
pub mod render_document;
pub mod render_project;
pub mod store;
pub mod workspace;

pub use activity::{dial_list, ActivityEntry, ActivityInverse, ActivityKind, ActivityLog, ActivityRecord};
pub use board::{BoardSession, SpawnRequest};
pub use canvas::{CanvasSession, CanvasStatus, HoldTarget, LoadedLook, LogLine, PreviewMode, RollOutcome, Take};
pub use catalog::{CommandKind, CommandSpec};
pub use clock::{iso8601, Clock, ManualClock, SystemClock};
pub use commands::{CommandEffect, CommandReply, Studio, StudioReply};
pub use dotwork_runtime::schema::Candidate;
pub use error::CommandError;
#[cfg(not(target_arch = "wasm32"))]
pub use fs_store::FileSystemStore;
pub use ids::CanvasInstanceId;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{ExportCompiler, ExportLoader};
pub use origin::EditOrigin;
pub use project::{
    is_zip, manifest_chunks, BrushworkProject, BundleContainer, CompileOutput, CompileProgress, CompileService,
    DotworkLoader, DotworkProject, EmbeddedBoardPackage, JsonDotworkLoader, LookProject, ManifestChunk, OpenedProject,
    ProjectData, ReadFile, SkinProject, StoreChunks, BOOK_FILE, CHUNK_FOLDER_SUFFIX,
};
pub use sha256::{content_hash, sha256_hex, HASH_PREFIX};
pub use store::{
    normalize, write_with_retry, AccessPolicy, BlobId, ExpectedRev, MemoryStore, ProjectStore, Rev, Roots, StoreEntry,
    StoreError, Stored,
};
pub use render_document::RenderDocumentSession;
pub use workspace::{ProjectCard, ProjectKind, WorkspaceConfig, WorkspaceHost, CARD_KEYS};
