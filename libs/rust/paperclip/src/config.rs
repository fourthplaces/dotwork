//! Unified project configuration (`dotwork.toml` and `.dotproj/project.json`) shared across
//! `paperclip`, `paperclip-html`, `pc-react`, `dotwork-cli`, and `dotwork-server`.
//!
//! Zero external TOML crate dependency: parses `[table]`, `[table.sub]`, `[[table.array]]`,
//! quoted strings, integers (including negative `-1`), booleans, and single/multi-line string arrays.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DOTWORK_CONFIG_FILENAME: &str = "dotwork.toml";

/// Project-level font declaration (web stylesheet URL or local font file).
/// Shared verbatim between `[[paperclip.fonts]]` in `dotwork.toml` and `"fonts"` in `.dotproj/project.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontConfig {
    /// Font family name for local `@font-face` rules (e.g. `"Manrope"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Local font file path (relative to config root or `.dotproj` root, e.g. `"assets/fonts/Manrope.woff2"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    /// Remote font stylesheet URL (e.g. Google Fonts CSS2 URL).
    #[serde(default, alias = "url", skip_serializing_if = "Option::is_none")]
    pub stylesheet: Option<String>,
    /// CSS `font-weight` descriptor (e.g. `"400"`, `"200 800"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<String>,
    /// CSS `font-style` descriptor (e.g. `"normal"`, `"italic"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// CSS `font-display` descriptor (defaults to `"swap"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// Optional CSS `unicode-range` descriptor.
    #[serde(default, alias = "unicode_range", skip_serializing_if = "Option::is_none")]
    pub unicode_range: Option<String>,
}

/// Asset resolution & embedding policy for local fonts, CSS `url(...)`, `asset(...)`, and `<img src="...">`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetPolicy {
    /// Maximum byte size to inline as `data:<mime>;base64,...`.
    /// `-1` = inline all local assets; `0` = never inline (emit/copy files); `None` = leave paths as-is unless target overrides.
    #[serde(default, alias = "embed_max_bytes", skip_serializing_if = "Option::is_none")]
    pub embed_max_bytes: Option<i64>,
    /// Output directory for copied non-inlined assets (relative to config root).
    #[serde(default, alias = "out_dir", skip_serializing_if = "Option::is_none")]
    pub out_dir: Option<String>,
    /// URL prefix prepended to emitted asset paths (e.g. `"/assets/"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Include a deterministic content hash in emitted asset filenames.
    #[serde(default, alias = "hash_names")]
    pub hash_names: bool,
    /// Emit bundler-friendly module imports for assets (e.g. Vite React builds).
    #[serde(default, alias = "import_as_module")]
    pub import_as_module: bool,
}

/// One compilation target profile (`[[paperclip.targets]]` in `dotwork.toml` or `"targets"` in `.dotproj/project.json`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetEmitConfig {
    /// Optional human/CLI target name (e.g. `"react"`, `"preview"`, `"tokens"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Outputs to emit, e.g. `["react.tsx", "css"]`, `["html"]`, `["react.d.ts"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emit: Vec<String>,
    /// Explicit ordered fallback targets when a shared contract lacks a specialization for this target
    /// (e.g. `mobile-web` declares `fallback = ["html"]`; native UI targets default to empty — zero
    /// silent HTML-to-native translation).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// Output directory relative to config root (defaults to co-located beside `.pc` sources).
    #[serde(default, alias = "out_dir", skip_serializing_if = "Option::is_none")]
    pub out_dir: Option<String>,
    /// Optional combined CSS filename for shared font/token/component styles.
    #[serde(default, alias = "main_css", skip_serializing_if = "Option::is_none")]
    pub main_css: Option<String>,
    /// Emit `.pc.d.ts` files for React target.
    #[serde(default, alias = "emit_dts")]
    pub emit_dts: bool,
    /// Per-target override for `assets.embed_max_bytes`.
    #[serde(default, alias = "embed_max_bytes", skip_serializing_if = "Option::is_none")]
    pub embed_max_bytes: Option<i64>,
    /// Per-target override for `assets.out_dir`.
    #[serde(default, alias = "asset_out_dir", skip_serializing_if = "Option::is_none")]
    pub asset_out_dir: Option<String>,
    /// Per-target override for `assets.prefix`.
    #[serde(default, alias = "asset_prefix", skip_serializing_if = "Option::is_none")]
    pub asset_prefix: Option<String>,
    /// Optional target package/module namespace (e.g. Kotlin `package` for `emit = ["compose"]`).
    #[serde(
        default,
        alias = "kotlin_package",
        alias = "kotlinPackage",
        skip_serializing_if = "Option::is_none"
    )]
    pub package: Option<String>,
}

impl TargetEmitConfig {
    /// Merge this target's asset overrides onto the project's base [`AssetPolicy`].
    pub fn effective_asset_policy(&self, base: &AssetPolicy) -> AssetPolicy {
        AssetPolicy {
            embed_max_bytes: self.embed_max_bytes.or(base.embed_max_bytes),
            out_dir: self.asset_out_dir.clone().or_else(|| base.out_dir.clone()),
            prefix: self.asset_prefix.clone().or_else(|| base.prefix.clone()),
            hash_names: base.hash_names,
            import_as_module: base.import_as_module,
        }
    }
}

fn default_paperclip_target() -> String {
    "react".to_string()
}

/// Package self-metadata declared by a reusable Paperclip package in `[paperclip.package]`
/// (`dotwork.toml`) or `"paperclip"` (`package.json`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageSelfConfig {
    /// Package name (e.g. `"@mothership/kit"`). Falls back to `package.json#name` or directory name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Directory containing `.pc` source files relative to the package root (defaults to `"pc"` if present, else `"."`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Optional single-file package entry relative to `dir` (defaults to `"index.pc"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Owner-scoped CSS token prefix for tokens declared by this package (e.g. `"ms"` -> `--ms-surface`).
    /// Never overwritten by a downstream consumer's `token_prefix`.
    #[serde(default, alias = "token_prefix", skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
    /// Compiled output directory for published packages (e.g. `"dist/pc"`).
    #[serde(default, alias = "out_dir", skip_serializing_if = "Option::is_none")]
    pub out_dir: Option<String>,
    /// Optional SwiftPM module name for `paperclip-native` SwiftUI imports (e.g. `"MothershipKit"`).
    #[serde(default, alias = "swift_module", skip_serializing_if = "Option::is_none")]
    pub swift_module: Option<String>,
    /// Optional Kotlin package name for `paperclip-native` Jetpack Compose imports (e.g. `"com.mothership.kit"`).
    #[serde(default, alias = "kotlin_package", skip_serializing_if = "Option::is_none")]
    pub kotlin_package: Option<String>,
}

/// Explicit external Paperclip package mount configured by a consumer in `dotwork.toml`
/// (`[paperclip.packages]` or `[[paperclip.packages]]`) or `.dotproj/project.json` (`"packages"`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageMountConfig {
    /// Bare package specifier (e.g. `"@mothership/kit"`).
    pub name: String,
    /// Path to the package root (relative to config root or absolute).
    pub path: String,
    /// Optional override for the package's `.pc` source directory relative to `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Optional override for the package's CSS token prefix.
    #[serde(default, alias = "token_prefix", skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
    /// Explicit read-only guard override (`false` by default for local mounts, `true` for `node_modules`).
    #[serde(default, alias = "read_only", skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    /// Optional override for the package's compiled output directory.
    #[serde(default, alias = "out_dir", skip_serializing_if = "Option::is_none")]
    pub out_dir: Option<String>,
    /// Optional override for SwiftUI module import name.
    #[serde(default, alias = "swift_module", skip_serializing_if = "Option::is_none")]
    pub swift_module: Option<String>,
    /// Optional override for Jetpack Compose package name.
    #[serde(default, alias = "kotlin_package", skip_serializing_if = "Option::is_none")]
    pub kotlin_package: Option<String>,
}

/// `[paperclip]` project configuration shared across `dotwork.toml` and `.dotproj/project.json`.
/// CSS emission mode for `target html` (`standard` scoped rules vs. `atomic` deduplicated classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CssMode {
    #[default]
    Standard,
    Atomic,
}

impl CssMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" | "scoped" => Some(Self::Standard),
            "atomic" => Some(Self::Atomic),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperclipProjectConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch: Vec<String>,
    #[serde(default, alias = "tokens_entry", skip_serializing_if = "Option::is_none")]
    pub tokens_entry: Option<String>,
    /// Optional readable CSS custom property prefix (e.g. `"dw"` -> `--dw-surface`).
    #[serde(default, alias = "token_prefix", skip_serializing_if = "Option::is_none")]
    pub token_prefix: Option<String>,
    #[serde(default = "default_paperclip_target")]
    pub target: String,
    #[serde(default, alias = "emit_dts")]
    pub emit_dts: bool,
    /// Optional HTML CSS emission mode (`"standard"` default, or `"atomic"` for deduplicated CSS).
    #[serde(default, alias = "css_mode")]
    pub css_mode: CssMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontConfig>,
    #[serde(default, alias = "global_styles", skip_serializing_if = "Vec::is_empty")]
    pub global_styles: Vec<String>,
    #[serde(default)]
    pub assets: AssetPolicy,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<TargetEmitConfig>,
    /// Self-metadata when this repo/folder is itself a reusable Paperclip package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageSelfConfig>,
    /// Explicitly mounted external Paperclip packages (`[paperclip.packages]` / `[[paperclip.packages]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<PackageMountConfig>,
    /// Enable automatic `node_modules` package resolution (defaults to `true` when omitted).
    #[serde(default, alias = "resolve_node_modules", skip_serializing_if = "Option::is_none")]
    pub resolve_node_modules: Option<bool>,
    /// Directories searched when resolving bare package imports (defaults to `["node_modules"]`).
    #[serde(default, alias = "module_dirs", skip_serializing_if = "Vec::is_empty")]
    pub module_dirs: Vec<String>,
    /// Multi-altitude static analysis & linting configuration (`[paperclip.lint]`).
    #[serde(default)]
    pub lint: crate::lint::LintConfig,
}

impl Default for PaperclipProjectConfig {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            entries: Vec::new(),
            watch: Vec::new(),
            tokens_entry: None,
            token_prefix: None,
            target: default_paperclip_target(),
            emit_dts: false,
            css_mode: CssMode::Standard,
            fonts: Vec::new(),
            global_styles: Vec::new(),
            assets: AssetPolicy::default(),
            targets: Vec::new(),
            package: None,
            packages: Vec::new(),
            resolve_node_modules: None,
            module_dirs: Vec::new(),
            lint: crate::lint::LintConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProjectConfig {
    #[serde(default = "default_player_js", alias = "player_js")]
    pub player_js: String,
}

fn default_player_js() -> String {
    "libs/player/dist/dotwork-player.js".to_string()
}

impl Default for ExportProjectConfig {
    fn default() -> Self {
        Self {
            player_js: default_player_js(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProjectConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Optional host-app stage configuration for `Surface::Web` (`[surface.web]` in `dotwork.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSurfaceConfig {
    /// Optional encapsulated surface root directory relative to project root (e.g. `"surfaces/web"` or `"."`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Optional dependency install command override (auto-inferred from native lockfile when omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
    /// Optional managed stage dev command (supports `${PORT}` placeholder; auto-inferred from `package.json#scripts.stage` when omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<String>,
    /// Optional declaration sync command (e.g. `"npm run sync:prism"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<String>,
    /// Host-app dev stage URL (e.g. `"http://localhost:5173/__dotwork/stage"` or `"http://127.0.0.1:${PORT}/__dotwork/stage"`).
    #[serde(default, alias = "stage_url", skip_serializing_if = "Option::is_none")]
    pub stage_url: Option<String>,
    /// Optional iframe sandbox attribute override for the host stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
}

/// Target surface runner configuration (`[surface.*]` in `dotwork.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceProjectConfig {
    #[serde(default)]
    pub web: WebSurfaceConfig,
}

/// Complete resolved `dotwork.toml` configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DotworkProjectConfig {
    pub config_path: Option<PathBuf>,
    pub root_dir: PathBuf,
    pub paperclip: PaperclipProjectConfig,
    pub export: ExportProjectConfig,
    pub mcp: McpProjectConfig,
    pub surface: SurfaceProjectConfig,
}

impl DotworkProjectConfig {
    /// Locate `dotwork.toml` walking upward from `start_dir` (or file's parent).
    pub fn find(start_dir: &Path) -> Option<PathBuf> {
        let mut dir = if start_dir.is_file() {
            start_dir.parent()?.to_path_buf()
        } else {
            start_dir.to_path_buf()
        };
        loop {
            let candidate = dir.join(DOTWORK_CONFIG_FILENAME);
            if candidate.is_file() {
                return Some(candidate);
            }
            if !dir.pop() {
                return None;
            }
        }
    }

    /// Load `dotwork.toml` starting from `start_dir` (a directory, a `.pc` file inside a repo,
    /// or an explicit `dotwork.toml` path).
    pub fn load(start_dir: &Path) -> Self {
        let config_path = if start_dir.is_file()
            && start_dir.file_name().and_then(|s| s.to_str()) == Some(DOTWORK_CONFIG_FILENAME)
        {
            Some(start_dir.to_path_buf())
        } else {
            Self::find(start_dir)
        };

        let root_dir = config_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| {
                if start_dir.is_file() {
                    start_dir
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."))
                } else {
                    start_dir.to_path_buf()
                }
            });

        let mut cfg = Self {
            config_path: config_path.clone(),
            root_dir,
            paperclip: PaperclipProjectConfig::default(),
            export: ExportProjectConfig::default(),
            mcp: McpProjectConfig::default(),
            surface: SurfaceProjectConfig::default(),
        };

        if let Some(ref path) = config_path {
            if let Ok(text) = fs::read_to_string(path) {
                cfg.apply_toml(&text);
            }
        }

        cfg.finalize_defaults();
        cfg
    }

    /// Parse `dotwork.toml` text into `self`.
    /// Supports `[section]`, `[section.sub]`, `[[paperclip.fonts]]`, `[[paperclip.targets]]`,
    /// strings, integers, booleans, and single/multi-line string arrays.
    pub fn apply_toml(&mut self, text: &str) {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ActiveTable {
            None,
            Paperclip,
            PaperclipAssets,
            PaperclipFont,
            PaperclipTarget,
            PaperclipPackageSelf,
            PaperclipPackagesMap,
            PaperclipPackageArray,
            PaperclipLint,
            PaperclipLintRules,
            PaperclipLintAltitudes,
            PaperclipLintPropertyTokens,
            PaperclipLintOverride,
            PaperclipLintOverrideRules,
            PaperclipLintLayer,
            Export,
            Mcp,
            SurfaceWeb,
        }

        let lines: Vec<&str> = text.lines().collect();
        let mut active = ActiveTable::None;
        let mut idx = 0;

        while idx < lines.len() {
            let cleaned = strip_comment(lines[idx]).trim();
            if cleaned.is_empty() {
                idx += 1;
                continue;
            }
            if cleaned.starts_with("[[") && cleaned.ends_with("]]") {
                let name = cleaned[2..cleaned.len() - 2].trim();
                active = match name {
                    "paperclip.fonts" => {
                        self.paperclip.fonts.push(FontConfig::default());
                        ActiveTable::PaperclipFont
                    }
                    "paperclip.targets" => {
                        self.paperclip.targets.push(TargetEmitConfig::default());
                        ActiveTable::PaperclipTarget
                    }
                    "paperclip.packages" => {
                        self.paperclip.packages.push(PackageMountConfig::default());
                        ActiveTable::PaperclipPackageArray
                    }
                    "paperclip.lint.overrides" => {
                        self.paperclip
                            .lint
                            .overrides
                            .push(crate::lint::PathLintOverride::default());
                        ActiveTable::PaperclipLintOverride
                    }
                    "paperclip.lint.layers" => {
                        self.paperclip
                            .lint
                            .layers
                            .push(crate::lint::LayerRule::default());
                        ActiveTable::PaperclipLintLayer
                    }
                    _ => ActiveTable::None,
                };
                idx += 1;
                continue;
            }
            if cleaned.starts_with('[') && cleaned.ends_with(']') {
                let name = cleaned[1..cleaned.len() - 1].trim();
                active = match name {
                    "paperclip" => ActiveTable::Paperclip,
                    "paperclip.assets" => ActiveTable::PaperclipAssets,
                    "paperclip.package" => {
                        if self.paperclip.package.is_none() {
                            self.paperclip.package = Some(PackageSelfConfig::default());
                        }
                        ActiveTable::PaperclipPackageSelf
                    }
                    "paperclip.packages" => ActiveTable::PaperclipPackagesMap,
                    "paperclip.lint" => ActiveTable::PaperclipLint,
                    "paperclip.lint.rules" => ActiveTable::PaperclipLintRules,
                    "paperclip.lint.altitudes" => ActiveTable::PaperclipLintAltitudes,
                    "paperclip.lint.property_tokens" | "paperclip.lint.propertyTokens" => {
                        ActiveTable::PaperclipLintPropertyTokens
                    }
                    "paperclip.lint.overrides.rules" => ActiveTable::PaperclipLintOverrideRules,
                    "export" => ActiveTable::Export,
                    "mcp" => ActiveTable::Mcp,
                    "surface.web" => ActiveTable::SurfaceWeb,
                    _ => ActiveTable::None,
                };
                idx += 1;
                continue;
            }

            if let Some((raw_k, raw_v)) = cleaned.split_once('=') {
                let key = raw_k.trim();
                let mut val = raw_v.trim().to_string();
                if val.starts_with('[') {
                    while bracket_depth(&val) > 0 && idx + 1 < lines.len() {
                        idx += 1;
                        let part = strip_comment(lines[idx]).trim();
                        if !part.is_empty() {
                            val.push(' ');
                            val.push_str(part);
                        }
                    }
                    let items = parse_string_array(&val);
                    match active {
                        ActiveTable::Paperclip => match key {
                            "dirs" => self.paperclip.dirs = items,
                            "entries" => self.paperclip.entries = items,
                            "watch" => self.paperclip.watch = items,
                            "global_styles" | "globalStyles" => self.paperclip.global_styles = items,
                            "module_dirs" | "moduleDirs" => self.paperclip.module_dirs = items,
                            _ => {}
                        },
                        ActiveTable::PaperclipTarget => {
                            if let Some(t) = self.paperclip.targets.last_mut() {
                                match key {
                                    "emit" => t.emit = items,
                                    "fallback" | "fallbacks" => t.fallback = items,
                                    _ => {}
                                }
                            }
                        }
                        ActiveTable::PaperclipLint => match key {
                            "tokens_only_in" | "tokensOnlyIn" => {
                                self.paperclip.lint.tokens_only_in = items;
                            }
                            "mixins_only_in" | "mixinsOnlyIn" => {
                                self.paperclip.lint.mixins_only_in = items;
                            }
                            "primitives_only_in" | "primitivesOnlyIn" => {
                                self.paperclip.lint.primitives_only_in = items;
                            }
                            "global_style_allowed_in" | "globalStyleAllowedIn" => {
                                self.paperclip.lint.global_style_allowed_in = items;
                            }
                            "primitive_tags" | "primitiveTags" => {
                                self.paperclip.lint.primitive_tags = items;
                            }
                            "locked_rules" | "lockedRules" => {
                                self.paperclip.lint.locked_rules = items;
                            }
                            "forbidden_css_props" | "forbiddenCssProps" => {
                                self.paperclip.lint.forbidden_css_props = items;
                            }
                            "spacing_scale" | "spacingScale" => {
                                let inner = val.trim().trim_start_matches('[').trim_end_matches(']');
                                self.paperclip.lint.spacing_scale = inner
                                    .split(',')
                                    .filter_map(|s| s.trim().trim_end_matches("px").parse::<u32>().ok())
                                    .collect();
                            }
                            _ => {}
                        },
                        ActiveTable::PaperclipLintPropertyTokens => {
                            let k = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                            self.paperclip.lint.property_tokens.insert(k, items);
                        }
                        ActiveTable::PaperclipLintOverride => {
                            if let Some(ov) = self.paperclip.lint.overrides.last_mut() {
                                if key == "paths" {
                                    ov.paths = items;
                                }
                            }
                        }
                        ActiveTable::PaperclipLintLayer => {
                            if let Some(layer) = self.paperclip.lint.layers.last_mut() {
                                match key {
                                    "paths" => layer.paths = items,
                                    "can_import" | "canImport" => layer.can_import = items,
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                } else {
                    match active {
                        ActiveTable::PaperclipLint => match key {
                            "preset" => {
                                if let Some(s) = parse_opt_string(&val) {
                                    if let Some(p) = crate::lint::LintPreset::parse(&s) {
                                        self.paperclip.lint.preset = p;
                                    }
                                }
                            }
                            "color_distance_threshold" | "colorDistanceThreshold" => {
                                if let Ok(v) = val.trim().parse::<u32>() {
                                    self.paperclip.lint.color_distance_threshold = v;
                                }
                            }
                            "overlap_min_props" | "overlapMinProps" => {
                                if let Ok(v) = val.trim().parse::<usize>() {
                                    self.paperclip.lint.overlap_min_props = v;
                                }
                            }
                            "overlap_min_percent" | "overlapMinPercent" => {
                                if let Ok(v) = val.trim().parse::<u8>() {
                                    self.paperclip.lint.overlap_min_percent = v;
                                }
                            }
                            "max_depth" | "maxDepth" => {
                                if let Ok(v) = val.trim().parse::<usize>() {
                                    self.paperclip.lint.max_depth = v;
                                }
                            }
                            "min_target_px" | "minTargetPx" => {
                                if let Ok(v) = val.trim().parse::<u32>() {
                                    self.paperclip.lint.min_target_px = v;
                                }
                            }
                            "min_font_px" | "minFontPx" => {
                                if let Ok(v) = val.trim().parse::<u32>() {
                                    self.paperclip.lint.min_font_px = v;
                                }
                            }
                            "box_sizing_border_box_global" | "boxSizingBorderBoxGlobal" => {
                                self.paperclip.lint.box_sizing_border_box_global =
                                    val.trim() == "true";
                            }
                            "require_logical_properties" | "requireLogicalProperties" => {
                                self.paperclip.lint.require_logical_properties =
                                    val.trim() == "true";
                            }
                            "check_unused_public" | "checkUnusedPublic" => {
                                self.paperclip.lint.check_unused_public = val.trim() == "true";
                            }
                            "check_wcag_contrast" | "checkWcagContrast" => {
                                self.paperclip.lint.check_wcag_contrast = val.trim() == "true";
                            }
                            "contrast_policy" | "contrastPolicy" => {
                                if let Some(s) = parse_opt_string(&val) {
                                    if let Some(p) = crate::lint::ContrastPolicy::parse(&s) {
                                        self.paperclip.lint.contrast_policy = p;
                                    }
                                }
                            }
                            _ => {}
                        },
                        ActiveTable::PaperclipLintRules => {
                            let k = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                            let raw_lvl = parse_opt_string(&val).unwrap_or_else(|| val.clone());
                            if let Some(lvl) = crate::lint::LintLevel::parse(&raw_lvl) {
                                self.paperclip.lint.rules.insert(k, lvl);
                            }
                        }
                        ActiveTable::PaperclipLintAltitudes => {
                            let k = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                            let raw_lvl = parse_opt_string(&val).unwrap_or_else(|| val.clone());
                            if let Some(lvl) = crate::lint::LintLevel::parse(&raw_lvl) {
                                self.paperclip.lint.altitudes.insert(k, lvl);
                            }
                        }
                        ActiveTable::PaperclipLintOverride => {
                            if let Some(ov) = self.paperclip.lint.overrides.last_mut() {
                                if key == "preset" {
                                    if let Some(s) = parse_opt_string(&val) {
                                        ov.preset = crate::lint::LintPreset::parse(&s);
                                    }
                                }
                            }
                        }
                        ActiveTable::PaperclipLintOverrideRules => {
                            if let Some(ov) = self.paperclip.lint.overrides.last_mut() {
                                let k = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                                let raw_lvl = parse_opt_string(&val).unwrap_or_else(|| val.clone());
                                if let Some(lvl) = crate::lint::LintLevel::parse(&raw_lvl) {
                                    ov.rules.insert(k, lvl);
                                }
                            }
                        }
                        ActiveTable::PaperclipLintLayer => {
                            if let Some(layer) = self.paperclip.lint.layers.last_mut() {
                                if key == "name" {
                                    if let Some(s) = parse_opt_string(&val) {
                                        layer.name = s;
                                    }
                                }
                            }
                        }
                        ActiveTable::Paperclip => match key {
                            "tokens_entry" | "tokensEntry" => {
                                self.paperclip.tokens_entry = parse_opt_string(&val);
                            }
                            "token_prefix" | "tokenPrefix" => {
                                self.paperclip.token_prefix = parse_opt_string(&val);
                            }
                            "target" => {
                                if let Some(s) = parse_opt_string(&val) {
                                    self.paperclip.target = s;
                                }
                            }
                            "emit_dts" | "emitDts" => {
                                self.paperclip.emit_dts = val.trim() == "true";
                            }
                            "css_mode" | "cssMode" => {
                                if let Some(s) = parse_opt_string(&val) {
                                    if let Some(m) = CssMode::parse(&s) {
                                        self.paperclip.css_mode = m;
                                    }
                                }
                            }
                            "resolve_node_modules" | "resolveNodeModules" => {
                                self.paperclip.resolve_node_modules = Some(val.trim() == "true");
                            }
                            _ => {}
                        },
                        ActiveTable::PaperclipPackageSelf => {
                            if let Some(p) = self.paperclip.package.as_mut() {
                                match key {
                                    "name" => p.name = parse_opt_string(&val),
                                    "dir" => p.dir = parse_opt_string(&val),
                                    "entry" => p.entry = parse_opt_string(&val),
                                    "token_prefix" | "tokenPrefix" => {
                                        p.token_prefix = parse_opt_string(&val);
                                    }
                                    "out_dir" | "outDir" => p.out_dir = parse_opt_string(&val),
                                    "swift_module" | "swiftModule" => {
                                        p.swift_module = parse_opt_string(&val);
                                    }
                                    "kotlin_package" | "kotlinPackage" => {
                                        p.kotlin_package = parse_opt_string(&val);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ActiveTable::PaperclipPackagesMap => {
                            let pkg_name = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                            if let Some(path) = parse_opt_string(&val) {
                                if let Some(existing) =
                                    self.paperclip.packages.iter_mut().find(|p| p.name == pkg_name)
                                {
                                    existing.path = path;
                                } else {
                                    self.paperclip.packages.push(PackageMountConfig {
                                        name: pkg_name,
                                        path,
                                        ..PackageMountConfig::default()
                                    });
                                }
                            }
                        }
                        ActiveTable::PaperclipPackageArray => {
                            if let Some(p) = self.paperclip.packages.last_mut() {
                                match key {
                                    "name" => {
                                        if let Some(s) = parse_opt_string(&val) {
                                            p.name = s;
                                        }
                                    }
                                    "path" => {
                                        if let Some(s) = parse_opt_string(&val) {
                                            p.path = s;
                                        }
                                    }
                                    "dir" => p.dir = parse_opt_string(&val),
                                    "token_prefix" | "tokenPrefix" => {
                                        p.token_prefix = parse_opt_string(&val);
                                    }
                                    "read_only" | "readOnly" => {
                                        p.read_only = Some(val.trim() == "true");
                                    }
                                    "out_dir" | "outDir" => p.out_dir = parse_opt_string(&val),
                                    "swift_module" | "swiftModule" => {
                                        p.swift_module = parse_opt_string(&val);
                                    }
                                    "kotlin_package" | "kotlinPackage" => {
                                        p.kotlin_package = parse_opt_string(&val);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ActiveTable::PaperclipAssets => match key {
                            "embed_max_bytes" | "embedMaxBytes" => {
                                self.paperclip.assets.embed_max_bytes = val.trim().parse::<i64>().ok();
                            }
                            "out_dir" | "outDir" => {
                                self.paperclip.assets.out_dir = parse_opt_string(&val);
                            }
                            "prefix" => {
                                self.paperclip.assets.prefix = parse_opt_string(&val);
                            }
                            "hash_names" | "hashNames" => {
                                self.paperclip.assets.hash_names = val.trim() == "true";
                            }
                            "import_as_module" | "importAsModule" => {
                                self.paperclip.assets.import_as_module = val.trim() == "true";
                            }
                            _ => {}
                        },
                        ActiveTable::PaperclipFont => {
                            if let Some(f) = self.paperclip.fonts.last_mut() {
                                match key {
                                    "family" => f.family = parse_opt_string(&val),
                                    "src" => f.src = parse_opt_string(&val),
                                    "stylesheet" | "url" => f.stylesheet = parse_opt_string(&val),
                                    "weight" => f.weight = parse_opt_string(&val),
                                    "style" => f.style = parse_opt_string(&val),
                                    "display" => f.display = parse_opt_string(&val),
                                    "unicode_range" | "unicodeRange" => {
                                        f.unicode_range = parse_opt_string(&val);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ActiveTable::PaperclipTarget => {
                            if let Some(t) = self.paperclip.targets.last_mut() {
                                match key {
                                    "name" => t.name = parse_opt_string(&val),
                                    "out_dir" | "outDir" => t.out_dir = parse_opt_string(&val),
                                    "main_css" | "mainCss" => t.main_css = parse_opt_string(&val),
                                    "emit_dts" | "emitDts" => t.emit_dts = val.trim() == "true",
                                    "embed_max_bytes" | "embedMaxBytes" => {
                                        t.embed_max_bytes = val.trim().parse::<i64>().ok();
                                    }
                                    "asset_out_dir" | "assetOutDir" => {
                                        t.asset_out_dir = parse_opt_string(&val);
                                    }
                                    "asset_prefix" | "assetPrefix" => {
                                        t.asset_prefix = parse_opt_string(&val);
                                    }
                                    "package" | "kotlin_package" | "kotlinPackage" => {
                                        t.package = parse_opt_string(&val);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ActiveTable::Export => {
                            if key == "player_js" || key == "playerJs" {
                                if let Some(s) = parse_opt_string(&val) {
                                    self.export.player_js = s;
                                }
                            }
                        }
                        ActiveTable::Mcp => {
                            if key == "url" {
                                self.mcp.url = parse_opt_string(&val);
                            }
                        }
                        ActiveTable::SurfaceWeb => match key {
                            "root" => {
                                self.surface.web.root = parse_opt_string(&val);
                            }
                            "install" => {
                                self.surface.web.install = parse_opt_string(&val);
                            }
                            "dev" => {
                                self.surface.web.dev = parse_opt_string(&val);
                            }
                            "sync" => {
                                self.surface.web.sync = parse_opt_string(&val);
                            }
                            "stage_url" | "stageUrl" => {
                                self.surface.web.stage_url = parse_opt_string(&val);
                            }
                            "sandbox" => {
                                self.surface.web.sandbox = parse_opt_string(&val);
                            }
                            _ => {}
                        },
                        ActiveTable::PaperclipLintPropertyTokens => {
                            let k = parse_opt_string(key).unwrap_or_else(|| key.to_string());
                            if let Some(s) = parse_opt_string(&val) {
                                self.paperclip.lint.property_tokens.insert(k, vec![s]);
                            }
                        }
                        ActiveTable::None => {}
                    }
                }
            }
            idx += 1;
        }
    }

    fn finalize_defaults(&mut self) {
        if self.paperclip.watch.is_empty() {
            let mut derived = self.paperclip.dirs.clone();
            for entry in &self.paperclip.entries {
                if let Some(parent) = Path::new(entry).parent() {
                    let s = parent.to_string_lossy().into_owned();
                    if !s.is_empty() && !derived.contains(&s) {
                        derived.push(s);
                    }
                }
            }
            self.paperclip.watch = derived;
        }
    }

    /// Resolve all configured `.pc` files (recursive scan of `paperclip.dirs` + explicit `paperclip.entries`).
    pub fn collect_pc_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::new();
        for dir in &self.paperclip.dirs {
            let abs = self.resolve_path(dir);
            if abs.is_dir() {
                walk_pc_dir(&abs, &mut out)?;
            }
        }
        for entry in &self.paperclip.entries {
            let abs = self.resolve_path(entry);
            if abs.is_file() && !out.contains(&abs) {
                out.push(abs);
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    pub fn resolve_path(&self, rel_or_abs: &str) -> PathBuf {
        let p = Path::new(rel_or_abs);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root_dir.join(p)
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "configPath": self.config_path.as_ref().map(|p| p.display().to_string()),
            "rootDir": self.root_dir.display().to_string(),
            "paperclip": {
                "dirs": self.paperclip.dirs,
                "entries": self.paperclip.entries,
                "watch": self.paperclip.watch,
                "tokensEntry": self.paperclip.tokens_entry,
                "target": self.paperclip.target,
                "emitDts": self.paperclip.emit_dts,
                "cssMode": self.paperclip.css_mode,
                "fonts": self.paperclip.fonts,
                "globalStyles": self.paperclip.global_styles,
                "assets": self.paperclip.assets,
                "targets": self.paperclip.targets,
                "package": self.paperclip.package,
                "packages": self.paperclip.packages,
                "resolveNodeModules": self.paperclip.resolve_node_modules,
                "moduleDirs": self.paperclip.module_dirs,
            },
            "export": {
                "playerJs": self.export.player_js,
            },
            "mcp": {
                "url": self.mcp.url,
            },
            "surface": {
                "web": {
                    "root": self.surface.web.root,
                    "install": self.surface.web.install,
                    "dev": self.surface.web.dev,
                    "sync": self.surface.web.sync,
                    "stageUrl": self.surface.web.stage_url,
                    "sandbox": self.surface.web.sandbox,
                },
            },
        })
    }
}

fn walk_pc_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            walk_pc_dir(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
    Ok(())
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => return &line[..i],
            _ => {}
        }
    }
    line
}

fn bracket_depth(s: &str) -> i32 {
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in s.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn parse_string_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        serde_json::from_str::<String>(trimmed)
            .unwrap_or_else(|_| trimmed[1..trimmed.len() - 1].to_string())
    } else if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_opt_string(raw: &str) -> Option<String> {
    let s = parse_string_scalar(raw);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn parse_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("");
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;

    for ch in inner.chars() {
        match in_quote {
            Some('"') => {
                if escaped {
                    cur.push(ch);
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    out.push(std::mem::take(&mut cur));
                    in_quote = None;
                } else {
                    cur.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => in_quote = Some(ch),
                _ => {}
            },
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fonts_assets_and_multi_targets_from_dotwork_toml() {
        let mut cfg = DotworkProjectConfig {
            config_path: None,
            root_dir: PathBuf::from("/workspace"),
            paperclip: PaperclipProjectConfig::default(),
            export: ExportProjectConfig::default(),
            mcp: McpProjectConfig::default(),
            surface: SurfaceProjectConfig::default(),
        };
        cfg.apply_toml(
            r#"
[paperclip]
dirs = [
  "design/pc",
]
tokens_entry = "design/pc/tokens.pc"
global_styles = ["./reset.css"]

[[paperclip.fonts]]
stylesheet = "https://fonts.googleapis.com/css2?family=Manrope:wght@400..700&display=swap"

[[paperclip.fonts]]
family = "JetBrains Mono"
src = "assets/fonts/JetBrainsMono.woff2"
weight = "400 700"
style = "normal"
display = "swap"

[paperclip.assets]
embed_max_bytes = -1
out_dir = "dist/assets"
prefix = "/assets/"
hash_names = true

[[paperclip.targets]]
name = "react"
emit = ["react.tsx", "css"]
out_dir = "src/generated"
emit_dts = true

[[paperclip.targets]]
name = "preview"
emit = ["html"]
out_dir = "dist/previews"
embed_max_bytes = -1
"#,
        );

        assert_eq!(cfg.paperclip.dirs, vec!["design/pc"]);
        assert_eq!(cfg.paperclip.global_styles, vec!["./reset.css"]);
        assert_eq!(cfg.paperclip.fonts.len(), 2);
        assert_eq!(
            cfg.paperclip.fonts[0].stylesheet.as_deref(),
            Some("https://fonts.googleapis.com/css2?family=Manrope:wght@400..700&display=swap")
        );
        assert_eq!(cfg.paperclip.fonts[1].family.as_deref(), Some("JetBrains Mono"));
        assert_eq!(
            cfg.paperclip.fonts[1].src.as_deref(),
            Some("assets/fonts/JetBrainsMono.woff2")
        );
        assert_eq!(cfg.paperclip.assets.embed_max_bytes, Some(-1));
        assert!(cfg.paperclip.assets.hash_names);
        assert_eq!(cfg.paperclip.targets.len(), 2);
        assert_eq!(cfg.paperclip.targets[0].emit, vec!["react.tsx", "css"]);
        assert!(cfg.paperclip.targets[0].emit_dts);
        assert_eq!(cfg.paperclip.targets[1].embed_max_bytes, Some(-1));
    }
}
