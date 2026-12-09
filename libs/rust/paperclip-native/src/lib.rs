//! First-party Native (SwiftUI + Jetpack Compose) codegen for Paperclip's Portable Core.
//!
//! Proves cross-platform triangulation of Paperclip's TypeScript-lite type system,
//! discriminated unions, optional records, semantic primitives (`insets`, `length`, `angle`,
//! `color`, `vec2`, `vec3`, `int`), design tokens, slots, and pure-`.pc` derived
//! `variant ... trigger { ... }` narrowing across Apple SwiftUI (Swift 6) and Android
//! Jetpack Compose (Kotlin).

#![forbid(unsafe_code)]

pub mod cli;
pub mod compose;
pub mod engine;
pub mod schema;
pub mod swift;
mod typography;

pub use compose::{
    compile_compose, compile_compose_with_options, compose_paperclip_runtime, ComposeOptions,
    ComposeOutput,
};
pub use engine::{
    compose_capabilities, swiftui_capabilities, ComposeTargetEngine, SwiftUiTargetEngine,
};
pub use schema::{compose_schema, swiftui_schema};
pub use swift::{
    compile_swiftui, compile_swiftui_app, compile_swiftui_with_options, swift_paperclip_runtime,
    SwiftUiAppFile, SwiftUiAppOutput, SwiftUiOptions, SwiftUiOutput,
};
