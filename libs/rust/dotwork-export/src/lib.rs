//! `dotwork-export`: everything that leaves the editor (docs/export-and-player-api.md).
//!
//! - [`container`]: the `.dotwork` file, JSON or a deterministic ZIP, verified on read (paths, CRCs,
//!   sizes, content hashes, media types, the bundle's problems) and written atomically.
//! - [`compile`]: the remix compiler. Overrides go into `config`; each stage re-runs only when its
//!   input hash changed, through a runner (the built-in shader stage, a poster renderer, or an AI/ML
//!   step the caller supplies) or fails with [`ExportError::NoRunner`]; a [`RenderReceipt`] records
//!   what made the result. `--targets web,ios,android` selects the shader targets.
//! - [`build`]: a bundle from an authored `skin.json` (its sub-skins flattened in, each `wgsl` pass
//!   compiled from its folder, every file read through the caller's reader or from inside the
//!   folder), a module folder, or the render host's paired `modules/<id>/` +
//!   `compiled/<id>/shader.wgsl` layout.
//! - [`progressive`]: the progressive `.dotwork` (a small manifest, content-hashed sibling chunks
//!   published before it) and a manifest-first reader whose [`LoadingPlan`] says what frame zero,
//!   each scene and the next scene need.
//! - [`published`]: `render-bundle/v2` from a `.dotwork`, for the render host and native players.
//! - [`upgrade_skin`]: a bundle's config re-applied onto a newer skin, with warnings.
//! - [`declare`]: `--types` (TypeScript), `--swift` and `--kotlin` from the public interface.
//! - [`standalone`]: the LayerThing Metal and Web exports, ported from `Export.swift`.
//! - [`player`]: the static web export, the player beside the bundles, never inside one.
//! - [`hash`], [`assets`], [`files`]: content hashes (exact for bytes and artifacts, quantized
//!   StableJSON for skins and stage inputs), asset checks, atomic files.
//!
//! [`RenderReceipt`]: dotwork_schema::RenderReceipt

#![forbid(unsafe_code)]

pub mod assets;
pub mod board_archive;
pub mod build;
pub mod compile;
mod compose;
pub mod container;
pub mod declare;
pub mod error;
pub mod files;
pub mod hash;
pub mod player;
pub mod progressive;
pub mod published;
pub mod standalone;
pub mod upgrade_skin;

pub use assets::{check_asset, extension_for, is_binary_media};
pub use board_archive::{
    is_board_archive, read_board_preview, BoardArchive, BOARD_ARCHIVE_ENTRY, BOARD_ASSETS_DIR,
    BOARD_PREVIEW_ENTRY, BOARD_SKINS_DIR,
};
pub use build::{
    bundle_for_module, bundle_for_skin, bundle_from_module_dir, bundle_from_skin_source,
    bundle_from_skin_source_with_remix, read_module, read_skin, render_host_module, sandboxed_module,
    skin_for_module, BuildOptions, CAPABILITIES_KEY, MAIN_NODE,
};
pub use compose::SUB_SKIN_SEPARATOR;
pub use compile::{
    apply_remix, compile, encode_png, encode_webp, legacy_stage_input_hash, parse_platforms, resolved_param,
    runner_name, skin_recipe, skin_shader_keys, stage_input_hash, target_set, CompileReport, NewAsset, PosterRenderer,
    PosterStage, RenderedFrame, Remix, Runners, ShaderSource, ShaderStage, SlotFill, StageOutput, StageRunner,
    PASS_KEY, RECIPE_KEY, SHADER_TOOL,
};
pub use container::{
    is_safe_entry_path, legacy_skin_hash, skin_hash, Container, PackedBundle, ReadLimits, ASSET_FOLDER, BUNDLE_ENTRY,
    POSTER_ENTRY, POSTER_MIME_TYPE,
};
pub use declare::{kotlin, swift, typescript, Surface};
pub use error::{ExportError, Result};
pub use files::{check_destination, file_inside, write_atomic, Staging};
pub use hash::{
    canonical_json, content_hash, hash_hex, stable_json, stable_value_hash, value_hash, HASH_PREFIX, STABLE_HASH_TAG,
};
pub use player::{web_player, Artwork, PLAYER_FILE};
pub use progressive::{
    publish_progressive, ChunkSource, LoadingPlan, ProgressiveBundle, ProgressiveOptions, PublishReport, SiblingChunks,
    ASSETS_SUFFIX,
};
pub use published::{published_bundle, Published};
pub use standalone::{metal, web, MetalRenderer, Reference, ReferenceRequest, BRIDGE_PATH};
pub use upgrade_skin::{upgrade_skin, SkinUpgrade};
