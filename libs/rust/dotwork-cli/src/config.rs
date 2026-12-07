//! Unified `dotwork.toml` configuration loader (re-exported from `paperclip::config`).
//!
//! Shares the exact same schema across `paperclip`, `paperclip-html`, `pc-react`,
//! `dotwork-cli`, `dotwork-server`, and `.dotproj/project.json`.

#![forbid(unsafe_code)]

pub use paperclip::config::DotworkProjectConfig as DotworkConfig;
