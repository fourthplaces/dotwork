//! Re-exports the in-process `oxc` TypeScript/TSX/JS bundler from `dotwork-compiler`.
//! Zero Node.js or `esbuild` subprocesses required.

pub use dotwork_compiler::code_bundler::{
    bundle_code_entry, find_esbuild_binary, normalize_code_path, BundleOutput, BundleTarget,
    CodeDiagnostic,
};
