//! Lint configuration, presets, rule metadata, and glob matching for Paperclip static analysis.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::lint::color::ContrastPolicy;

/// Severity level for a lint rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LintLevel {
    Off,
    Warn,
    Error,
}

impl LintLevel {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "false" | "0" => Some(Self::Off),
            "warn" | "warning" | "1" => Some(Self::Warn),
            "error" | "err" | "strict" | "2" => Some(Self::Error),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Built-in strictness posture for Paperclip linting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LintPreset {
    /// Disable all lint rules (compiler syntax/graph/type checks still run).
    Off,
    /// Only catch definite mechanical bugs (unknown CSS, invalid nesting, quoted comma stacks, contradictory variants).
    Relaxed,
    /// Balanced default: mechanical bugs + high-signal hygiene + non-blocking design-system warnings.
    #[default]
    Recommended,
    /// Mechanically strict: token discipline, reuse, HTML/CSS hygiene, and org rules enforced as errors.
    Strict,
}

impl LintPreset {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(Self::Off),
            "relaxed" | "minimal" => Some(Self::Relaxed),
            "recommended" | "default" => Some(Self::Recommended),
            "strict" | "all" => Some(Self::Strict),
            _ => None,
        }
    }
}

/// High-level lint altitude category (dialable in bulk via `[paperclip.lint.altitudes]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleCategory {
    Tokens,
    Reuse,
    Css,
    Html,
    State,
    Architecture,
    DeadCode,
}

impl RuleCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tokens => "tokens",
            Self::Reuse => "reuse",
            Self::Css => "css",
            Self::Html => "html",
            Self::State => "state",
            Self::Architecture => "architecture",
            Self::DeadCode => "dead-code",
        }
    }
}

/// Static rule descriptor used for preset resolution, docs, and CLI introspection.
#[derive(Debug, Clone, Copy)]
pub struct RuleMeta {
    pub id: &'static str,
    pub category: RuleCategory,
    pub relaxed: LintLevel,
    pub recommended: LintLevel,
    pub strict: LintLevel,
    pub description: &'static str,
}

/// Ordered UI architecture layer boundary (`[[paperclip.lint.layers]]`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerRule {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, alias = "can_import", skip_serializing_if = "Vec::is_empty")]
    pub can_import: Vec<String>,
}

/// Path-scoped lint strictness override (`[[paperclip.lint.overrides]]`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathLintOverride {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<LintPreset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, LintLevel>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub altitudes: BTreeMap<String, LintLevel>,
}

/// Project-wide `[paperclip.lint]` configuration shared across `dotwork.toml`, CLI, LSP, and MCP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintConfig {
    #[serde(default)]
    pub preset: LintPreset,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, LintLevel>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub altitudes: BTreeMap<String, LintLevel>,
    /// Files/globs allowed to declare tokens (auto-inferred from `TokenFile`s when empty in strict mode).
    #[serde(default, alias = "tokens_only_in", skip_serializing_if = "Vec::is_empty")]
    pub tokens_only_in: Vec<String>,
    /// Files/globs allowed to declare public style mixins.
    #[serde(default, alias = "mixins_only_in", skip_serializing_if = "Vec::is_empty")]
    pub mixins_only_in: Vec<String>,
    /// Files/globs allowed to author raw interactive HTML primitives (e.g. `<button>`, `<input>`).
    #[serde(default, alias = "primitives_only_in", skip_serializing_if = "Vec::is_empty")]
    pub primitives_only_in: Vec<String>,
    /// Optional glob allowlist restricting which files may use `style global "..."` escapes.
    #[serde(default, alias = "global_style_allowed_in", skip_serializing_if = "Vec::is_empty")]
    pub global_style_allowed_in: Vec<String>,
    /// Raw HTML tags restricted to `primitives_only_in` when that list is non-empty.
    #[serde(default, alias = "primitive_tags", skip_serializing_if = "Vec::is_empty")]
    pub primitive_tags: Vec<String>,
    /// Property-to-token-prefix bindings (Stylelint-style semantic token enforcement).
    /// Example: `"background" => ["surface", "panel", "bg", "tint", "glass", "accent", "danger"]`.
    #[serde(default, alias = "property_tokens", skip_serializing_if = "BTreeMap::is_empty")]
    pub property_tokens: BTreeMap<String, Vec<String>>,
    /// Rules that cannot be bypassed with inline `// pc-allow(...)`.
    #[serde(default, alias = "locked_rules", skip_serializing_if = "Vec::is_empty")]
    pub locked_rules: Vec<String>,
    /// Project-forbidden CSS properties (e.g. `["backdropFilter", "float"]`).
    #[serde(default, alias = "forbidden_css_props", skip_serializing_if = "Vec::is_empty")]
    pub forbidden_css_props: Vec<String>,
    /// Explicit spacing scale in px (auto-inferred from spacing tokens when empty).
    #[serde(default, alias = "spacing_scale", skip_serializing_if = "Vec::is_empty")]
    pub spacing_scale: Vec<u32>,
    /// Perceptual CIE Lab ΔE threshold (in integer units, default `5`) for near-match / colliding colors.
    #[serde(default = "default_color_distance_threshold", alias = "color_distance_threshold")]
    pub color_distance_threshold: u32,
    /// Minimum shared visual declarations before flagging style/mixin overlap (default `4`).
    #[serde(default = "default_overlap_min_props", alias = "overlap_min_props")]
    pub overlap_min_props: usize,
    /// Minimum overlap percentage (0..=100, default `75`) for mixin/component overlap.
    #[serde(default = "default_overlap_min_percent", alias = "overlap_min_percent")]
    pub overlap_min_percent: u8,
    /// Max render-tree nesting depth before flagging `html-max-depth` (default `10`).
    #[serde(default = "default_max_depth", alias = "max_depth")]
    pub max_depth: usize,
    /// Minimum interactive target size in px (default `20` for desktop; set `44` for mobile).
    #[serde(default = "default_min_target_px", alias = "min_target_px")]
    pub min_target_px: u32,
    /// Minimum readable text font size in px (default `10`).
    #[serde(default = "default_min_font_px", alias = "min_font_px")]
    pub min_font_px: u32,
    /// Assume global `box-sizing: border-box` reset (default `true`).
    #[serde(default = "default_true", alias = "box_sizing_border_box_global")]
    pub box_sizing_border_box_global: bool,
    /// Opt-in RTL/i18n logical property enforcement (`marginInline`/`paddingInline`).
    #[serde(default, alias = "require_logical_properties")]
    pub require_logical_properties: bool,
    /// Check unused `public` symbols as well (for app repos, off by default for libraries/kits).
    #[serde(default, alias = "check_unused_public")]
    pub check_unused_public: bool,
    /// Enforce WCAG AA contrast (default `true` in recommended/strict).
    #[serde(default = "default_true", alias = "check_wcag_contrast")]
    pub check_wcag_contrast: bool,
    /// Readability standard governing static and rendered text contrast checks.
    #[serde(default, alias = "contrast_policy")]
    pub contrast_policy: ContrastPolicy,
    /// Ordered import-layer rules (`[[paperclip.lint.layers]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerRule>,
    /// Path-scoped overrides (`[[paperclip.lint.overrides]]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<PathLintOverride>,
}

fn default_color_distance_threshold() -> u32 {
    5
}
fn default_overlap_min_props() -> usize {
    4
}
fn default_overlap_min_percent() -> u8 {
    75
}
fn default_max_depth() -> usize {
    10
}
fn default_min_target_px() -> u32 {
    20
}
fn default_min_font_px() -> u32 {
    10
}
fn default_true() -> bool {
    true
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            preset: LintPreset::Recommended,
            rules: BTreeMap::new(),
            altitudes: BTreeMap::new(),
            tokens_only_in: Vec::new(),
            mixins_only_in: Vec::new(),
            primitives_only_in: Vec::new(),
            global_style_allowed_in: Vec::new(),
            primitive_tags: Vec::new(),
            property_tokens: BTreeMap::new(),
            locked_rules: Vec::new(),
            forbidden_css_props: Vec::new(),
            spacing_scale: Vec::new(),
            color_distance_threshold: default_color_distance_threshold(),
            overlap_min_props: default_overlap_min_props(),
            overlap_min_percent: default_overlap_min_percent(),
            max_depth: default_max_depth(),
            min_target_px: default_min_target_px(),
            min_font_px: default_min_font_px(),
            box_sizing_border_box_global: true,
            require_logical_properties: false,
            check_unused_public: false,
            check_wcag_contrast: true,
            contrast_policy: ContrastPolicy::default(),
            layers: Vec::new(),
            overrides: Vec::new(),
        }
    }
}

impl LintConfig {
    pub fn strict() -> Self {
        Self {
            preset: LintPreset::Strict,
            ..Self::default()
        }
    }

    pub fn relaxed() -> Self {
        Self {
            preset: LintPreset::Relaxed,
            ..Self::default()
        }
    }

    pub fn is_locked(&self, rule_id: &str) -> bool {
        let bare = normalize_rule_id(rule_id);
        self.locked_rules
            .iter()
            .any(|r| normalize_rule_id(r) == bare)
    }

    /// Resolve the effective [`LintLevel`] for `rule_id` in `file_path`, taking preset,
    /// altitude overrides, per-rule overrides, and matching `[[paperclip.lint.overrides]]` into account.
    pub fn effective_level(&self, rule_id: &str, file_path: &str) -> LintLevel {
        let bare = normalize_rule_id(rule_id);
        let meta = lookup_rule_meta(bare);

        // Determine active preset (last matching path override wins).
        let mut active_preset = self.preset;
        for ov in &self.overrides {
            if matches_any_glob(&ov.paths, file_path) {
                if let Some(p) = ov.preset {
                    active_preset = p;
                }
            }
        }
        if active_preset == LintPreset::Off {
            // Explicit per-rule override can still opt in a specific rule.
            for ov in self.overrides.iter().rev() {
                if matches_any_glob(&ov.paths, file_path) {
                    if let Some(&lvl) = find_rule_override(&ov.rules, bare) {
                        return lvl;
                    }
                }
            }
            if let Some(&lvl) = find_rule_override(&self.rules, bare) {
                return lvl;
            }
            return LintLevel::Off;
        }

        let mut level = match (meta, active_preset) {
            (Some(m), LintPreset::Relaxed) => m.relaxed,
            (Some(m), LintPreset::Recommended) => m.recommended,
            (Some(m), LintPreset::Strict) => m.strict,
            (None, LintPreset::Strict) => LintLevel::Error,
            (None, LintPreset::Recommended) => LintLevel::Warn,
            (None, LintPreset::Relaxed) => LintLevel::Off,
            (_, LintPreset::Off) => LintLevel::Off,
        };

        // Altitude override from global config.
        if let Some(m) = meta {
            if let Some(&alt_lvl) = self.altitudes.get(m.category.as_str()) {
                level = alt_lvl;
            }
        }
        // Global per-rule override.
        if let Some(&rule_lvl) = find_rule_override(&self.rules, bare) {
            level = rule_lvl;
        }

        // Path-scoped overrides (applied in order so later entries override earlier ones).
        for ov in &self.overrides {
            if matches_any_glob(&ov.paths, file_path) {
                if let Some(m) = meta {
                    if let Some(&alt_lvl) = ov.altitudes.get(m.category.as_str()) {
                        level = alt_lvl;
                    }
                }
                if let Some(&rule_lvl) = find_rule_override(&ov.rules, bare) {
                    level = rule_lvl;
                }
            }
        }

        level
    }
}

fn find_rule_override<'a>(
    map: &'a BTreeMap<String, LintLevel>,
    bare_id: &str,
) -> Option<&'a LintLevel> {
    map.get(bare_id)
        .or_else(|| map.get(&format!("pc.lint.{bare_id}")))
        .or_else(|| map.get(&format!("pc.{bare_id}")))
}

/// Normalize `"pc.lint.no-magic-color"` or `"pc.no_magic_color"` -> `"no-magic-color"`.
pub fn normalize_rule_id(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("pc.lint.")
        .or_else(|| trimmed.strip_prefix("pc."))
        .unwrap_or(trimmed)
}

/// Simple glob matcher supporting `*` (single segment), `**` (any segments), and suffix/basename matches.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim().replace('\\', "/");
    let p = path.trim().replace('\\', "/");
    let p = p.trim_start_matches("./");
    let pat = pat.trim_start_matches("./");

    if pat == p || pat == "**" {
        return true;
    }
    // Basename match when pattern contains no `/` (e.g. `"tokens.pc"` matches `"pc/tokens.pc"`).
    if !pat.contains('/') {
        let base = p.rsplit('/').next().unwrap_or(p);
        if wildcard_match(pat, base) {
            return true;
        }
    }
    glob_segments_match(
        &pat.split('/').collect::<Vec<_>>(),
        &p.split('/').collect::<Vec<_>>(),
    )
}

pub fn matches_any_glob(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|pat| glob_match(pat, path))
}

fn glob_segments_match(pat: &[&str], path: &[&str]) -> bool {
    if pat.is_empty() {
        return path.is_empty();
    }
    if pat[0] == "**" {
        // Match zero or more path segments.
        for skip in 0..=path.len() {
            if glob_segments_match(&pat[1..], &path[skip..]) {
                return true;
            }
        }
        return false;
    }
    if path.is_empty() {
        return false;
    }
    if wildcard_match(pat[0], path[0]) {
        glob_segments_match(&pat[1..], &path[1..])
    } else {
        false
    }
}

fn wildcard_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_idx, mut match_idx) = (None, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Complete registry of built-in core + HTML/CSS lint rules with their preset defaults.
pub const ALL_RULES: &[RuleMeta] = &[
    // ── 1. Token Discipline & Theming ──────────────────────────────────────────
    RuleMeta {
        id: "no-magic-color",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow hardcoded color literals; reuse or promote a design token.",
    },
    RuleMeta {
        id: "no-magic-spacing",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow hardcoded spacing literals; use spacing tokens.",
    },
    RuleMeta {
        id: "no-magic-radius",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow hardcoded border-radius literals; use radius tokens.",
    },
    RuleMeta {
        id: "no-magic-typography",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow hardcoded font sizes or families when typography tokens exist.",
    },
    RuleMeta {
        id: "no-magic-shadow",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Prefer shared shadow tokens or elevation mixins over inline shadows.",
    },
    RuleMeta {
        id: "no-magic-z-index",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow arbitrary magic z-index integers; use semantic layer tokens.",
    },
    RuleMeta {
        id: "no-magic-border-width",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Disallow non-hairline (>1px) hardcoded border widths.",
    },
    RuleMeta {
        id: "no-magic-motion",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Prefer shared transition presets or motion tokens over inline durations/curves.",
    },
    RuleMeta {
        id: "no-magic-opacity",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Disallow fractional hardcoded opacity values outside 0 and 1.",
    },
    RuleMeta {
        id: "token-category-mismatch",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow using a token from the wrong semantic category (e.g. spacing token on radius).",
    },
    RuleMeta {
        id: "duplicate-token",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow duplicate raw tokens with identical values across all variants.",
    },
    RuleMeta {
        id: "near-duplicate-token",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when two color tokens are perceptually almost identical without variant divergence.",
    },
    RuleMeta {
        id: "off-scale-token",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Warn when a newly defined spacing token falls outside the project's spacing scale.",
    },
    RuleMeta {
        id: "incomplete-theme-variant",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require base color tokens to define overrides for every declared theme variant.",
    },
    RuleMeta {
        id: "wcag-contrast",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Verify static WCAG AA contrast across base and declared theme variants.",
    },
    // ── 2. Reuse, Overlap & Drift ──────────────────────────────────────────────
    RuleMeta {
        id: "prefer-mixin",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Extend an existing public style mixin when an element duplicates its declarations.",
    },
    RuleMeta {
        id: "redundant-mixin-override",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow re-declaring the exact same value already inherited from an extended mixin.",
    },
    RuleMeta {
        id: "extract-mixin",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Detect repeated visual style clusters across components that should become a mixin.",
    },
    RuleMeta {
        id: "duplicate-component",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Detect near-duplicate components with high structural and stylistic overlap.",
    },
    RuleMeta {
        id: "repeated-trigger",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Extract repeated media/container/ancestor trigger queries into shared public triggers.",
    },
    RuleMeta {
        id: "override-abuse",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when callers repeatedly override internal styles or chain deep fragile override paths.",
    },
    // ── 3. Strict CSS Hygiene (paperclip-html) ─────────────────────────────────
    RuleMeta {
        id: "css-quoted-comma-list",
        category: RuleCategory::Css,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Catch comma-separated font stacks / lists accidentally wrapped in a single string.",
    },
    RuleMeta {
        id: "css-unknown-property",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow unknown or typoed CSS property names.",
    },
    RuleMeta {
        id: "css-invalid-value",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow invalid CSS values, missing length units, or invalid keyword values.",
    },
    RuleMeta {
        id: "css-no-important",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow `!important` in zero-cascade Paperclip styles.",
    },
    RuleMeta {
        id: "css-shorthand-override",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow shorthand declarations that silently clobber earlier longhand declarations.",
    },
    RuleMeta {
        id: "css-inert-property",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Catch no-op CSS properties (e.g. gap without flex/grid, backdropFilter on opaque fill, broken ellipsis).",
    },
    RuleMeta {
        id: "css-inert-child-property",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Catch child layout properties incompatible with parent (flex in non-flex parent, flex ellipsis missing minWidth: 0).",
    },
    RuleMeta {
        id: "css-sticky-trap",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Catch `position: sticky` missing inset or trapped inside an `overflow: hidden` ancestor.",
    },
    RuleMeta {
        id: "css-stacking-context-trap",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when a child `zIndex` is trapped inside an ancestor's transform/filter/backdropFilter stacking context.",
    },
    RuleMeta {
        id: "css-unanchored-absolute",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Warn when `position: absolute` has no positioned ancestor inside its component.",
    },
    RuleMeta {
        id: "css-no-fixed-in-component",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Warn on `position: fixed` inside reusable components (breaks canvas/Shadow DOM/transforms).",
    },
    RuleMeta {
        id: "css-absolute-spaghetti",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag 3+ sibling elements using absolute pixel coordinates instead of flex/grid layout.",
    },
    RuleMeta {
        id: "css-no-transition-all",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow `transition: all`; specify explicit compositor properties.",
    },
    RuleMeta {
        id: "css-layout-animation",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when transitioning layout-triggering properties (width/height/top/left/margin/padding).",
    },
    RuleMeta {
        id: "css-defensive",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Defensive CSS checks (100vh->100dvh, overscrollBehavior: contain on overlays, img objectFit, backgroundRepeat, box-model overflow, deprecated CSS).",
    },
    RuleMeta {
        id: "css-negative-magic-margin",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Disallow negative margins beyond -1px optical hairlines.",
    },
    RuleMeta {
        id: "css-logical-properties",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Off,
        description: "Opt-in RTL enforcement: prefer logical marginInline/paddingInline over physical left/right.",
    },
    RuleMeta {
        id: "css-forbidden-property",
        category: RuleCategory::Css,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow project-configured forbidden CSS properties.",
    },
    RuleMeta {
        id: "css-property-casing",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Enforce consistent camelCase CSS property naming inside Paperclip.",
    },
    // ── 4. Strict HTML Semantics & Accessibility (paperclip-html) ──────────────
    RuleMeta {
        id: "html-clickable-non-interactive",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow clickable div/span elements; use `<button>` or `<a>`.",
    },
    RuleMeta {
        id: "html-button-type",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require explicit `type` attribute on `<button>` elements.",
    },
    RuleMeta {
        id: "html-img-alt",
        category: RuleCategory::Html,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Require `alt` attribute on `<img>` elements.",
    },
    RuleMeta {
        id: "html-icon-button-label",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require `aria-label` or `title` on icon-only buttons/links without text or slots.",
    },
    RuleMeta {
        id: "html-anchor-validity",
        category: RuleCategory::Html,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Require `href` on `<a>` and `rel=\"noopener noreferrer\"` with `target=\"_blank\"`.",
    },
    RuleMeta {
        id: "html-nested-interactive",
        category: RuleCategory::Html,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow nested interactive elements (e.g. `<button>` inside `<a>` or `<button>`), including across components.",
    },
    RuleMeta {
        id: "html-invalid-nesting",
        category: RuleCategory::Html,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow invalid HTML content-model nesting (block inside `<p>`/`<span>`, `<li>` outside list, duplicate id).",
    },
    RuleMeta {
        id: "html-focus-visible",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require `:focus-visible`/`:focus` styling when an interactive control defines `:hover` or removes `outline`.",
    },
    RuleMeta {
        id: "html-disabled-state",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Encourage visual disabled styling when a control declares a `disabled` prop or variant.",
    },
    RuleMeta {
        id: "html-target-size",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Flag interactive buttons/links with explicit fixed dimensions below minimum click/touch target size.",
    },
    RuleMeta {
        id: "html-min-font-size",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Flag text below minimum readable font size.",
    },
    RuleMeta {
        id: "html-no-user-select-prose",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow `userSelect: none` on readable prose tags (`p`, `article`, `code`).",
    },
    RuleMeta {
        id: "html-primitive-ownership",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Restrict raw HTML primitives (e.g. `<button>`, `<input>`) to configured primitive files.",
    },
    RuleMeta {
        id: "html-wrapper-div-soup",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Flag unstyled, unnamed single-child wrapper `<div>` elements.",
    },
    RuleMeta {
        id: "html-max-depth",
        category: RuleCategory::Reuse,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when component DOM nesting depth exceeds configured maximum.",
    },
    RuleMeta {
        id: "html-inline-escape-hatch",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow inline `style` attribute strings on elements inside `.pc` files.",
    },
    // ── 5. Paperclip State, Motion & Semantics ─────────────────────────────────
    RuleMeta {
        id: "contradictory-variant-combo",
        category: RuleCategory::State,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Catch impossible AND combinations of mutually exclusive variant states.",
    },
    RuleMeta {
        id: "unstyled-variant-arm",
        category: RuleCategory::State,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when a non-default arm of an exclusive variant is never styled or referenced.",
    },
    RuleMeta {
        id: "duplicate-decl",
        category: RuleCategory::State,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow duplicate property declarations within the same style block.",
    },
    RuleMeta {
        id: "redundant-variant-decl",
        category: RuleCategory::State,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow `style variant` declarations that repeat the exact base value.",
    },
    RuleMeta {
        id: "empty-style-block",
        category: RuleCategory::State,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow empty `style {}` blocks with no declarations and no extends.",
    },
    RuleMeta {
        id: "legacy-var-syntax",
        category: RuleCategory::State,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Prefer modern bare `ns.token` references over legacy `var(ns.token)`.",
    },
    RuleMeta {
        id: "docco-invalid-bounds",
        category: RuleCategory::State,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Validate `@min`/`@max` ordering and default values on Inspector prop docco.",
    },
    RuleMeta {
        id: "invalid-frame-bounds",
        category: RuleCategory::State,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Validate `@frame(x, y, width, height)` artboard bounds have finite coordinates and positive width/height.",
    },
    RuleMeta {
        id: "no-overlapping-frames",
        category: RuleCategory::State,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Disallow overlapping `@frame(x, y, width, height)` canvas artboards in the same document.",
    },
    // ── 6. Organizational Architecture ─────────────────────────────────────────
    RuleMeta {
        id: "tokens-only-in",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Restrict token declarations to designated token files (auto-inferred from TokenFiles).",
    },
    RuleMeta {
        id: "mixins-only-in",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Error,
        description: "Restrict public style mixin declarations to designated mixin files.",
    },
    RuleMeta {
        id: "layer-import-violation",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Enforce configured UI architecture layer import boundaries.",
    },
    RuleMeta {
        id: "naming-convention",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Enforce PascalCase components and camelCase tokens/mixins.",
    },
    // ── 7. Graph Cleanliness, Dead Code & Allowances ───────────────────────────
    RuleMeta {
        id: "unused-token",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag unused private (or app-mode public) tokens.",
    },
    RuleMeta {
        id: "unused-mixin",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag unused private style mixins.",
    },
    RuleMeta {
        id: "style-global-escape",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Audit explicit `style global \"...\"` boundary escapes (enforce allowlists and warn on non-slot elements).",
    },
    RuleMeta {
        id: "slot-non-ambient-style",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag box/layout properties inside ambient `slot { style { ... } }` blocks (slots are insertion boundaries, not layout boxes).",
    },
    RuleMeta {
        id: "unused-component",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag unused private components.",
    },
    RuleMeta {
        id: "unused-variant",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag component variants never referenced in styles, transitions, or blends.",
    },
    RuleMeta {
        id: "unused-import",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag unused `import` declarations.",
    },
    RuleMeta {
        id: "shadowed-token",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Warn,
        description: "Warn when a local token shadows an imported token of the same name.",
    },
    RuleMeta {
        id: "invalid-allow",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Error,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Require `// pc-allow(<rule>): <reason>` with specific rule(s) and non-empty reason.",
    },
    RuleMeta {
        id: "unnecessary-allow",
        category: RuleCategory::DeadCode,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag stale `// pc-allow(...)` comments whose rule no longer triggers.",
    },
    RuleMeta {
        id: "native-target-size",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require interactive native controls (`Button`, `Toggle`, `Switch`, `IconButton`, `Slider`) to meet platform minimum touch targets (44pt SwiftUI / 48dp Compose).",
    },
    RuleMeta {
        id: "native-a11y-label",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require accessible labels (`label`/`accessibilityLabel` on SwiftUI, `contentDescription` on Compose) on icon-only interactive controls and images.",
    },
    RuleMeta {
        id: "native-min-font-size",
        category: RuleCategory::Architecture,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Flag explicit native font sizes smaller than 11pt/11sp that impair legibility.",
    },
    // ── 8. Rendered Accessibility, Optical Craft & Taste Steering Wheel ────────
    RuleMeta {
        id: "a11y-rendered-contrast",
        category: RuleCategory::Tokens,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Verify ground-truth rendered text readability over gradients, frosted glass, images, and shaders.",
    },
    RuleMeta {
        id: "a11y-nontext-contrast",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require standalone icons, control borders, and interactive cues to achieve >= 3:1 rendered contrast.",
    },
    RuleMeta {
        id: "a11y-focus-ring-visible",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Verify `:focus-visible` renders an unclipped, >= 3:1 visible indicator on interactive controls.",
    },
    RuleMeta {
        id: "a11y-accessible-name",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Require every rendered interactive control to expose a non-empty computed accessible name.",
    },
    RuleMeta {
        id: "a11y-reduced-motion",
        category: RuleCategory::State,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Encourage reduced-motion awareness when authoring continuous or large-scale animations.",
    },
    RuleMeta {
        id: "optical-concentric-radius",
        category: RuleCategory::Css,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Encourage optically concentric nested border radii (`innerRadius ~= outerRadius - padding`).",
    },
    RuleMeta {
        id: "taste-no-emoji-icons",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Off,
        strict: LintLevel::Warn,
        description: "Prefer vector icons over raw emoji characters inside UI chrome and interactive buttons.",
    },
    RuleMeta {
        id: "visual-horizontal-overflow",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow horizontal viewport overflow in rendered mobile and desktop layout checks.",
    },
    RuleMeta {
        id: "visual-text-clipping",
        category: RuleCategory::Css,
        relaxed: LintLevel::Warn,
        recommended: LintLevel::Error,
        strict: LintLevel::Error,
        description: "Disallow silent text truncation or clipping inside fixed-size containers.",
    },
    RuleMeta {
        id: "visual-touch-target",
        category: RuleCategory::Html,
        relaxed: LintLevel::Off,
        recommended: LintLevel::Warn,
        strict: LintLevel::Error,
        description: "Verify interactive controls meet rendered touch/pointer target dimensions.",
    },
];

/// Flat, human-friendly AI Standards view synced bidirectionally with `[paperclip.lint]` in
/// `dotwork.toml` and surfaced in Dotwork Studio `Project Settings` (`⌘,`) and `⌘/` Spotlight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStandardsConfig {
    /// `"freeform"` (relaxed) | `"crafted"` (recommended) | `"strict"`.
    pub posture: String,
    /// Active contrast standard (`off` | `wcag-aa` | `wcag-aa+apca` | `apca` | `wcag-aaa`).
    pub readability: ContrastPolicy,
    /// Auto-protect text over gradients, frosted glass, images, and shaders (`a11y-rendered-contrast`).
    pub media_scrims: bool,
    /// Visible focus rings, accessible names & 44px touch targets.
    pub focus_ergonomics: bool,
    /// Concentric border radii & typography ergonomics.
    pub optical_craft: bool,
    /// Strict token reuse, mixin discipline & no raw emoji icons.
    pub tokens_and_restraint: bool,
    /// Narrow 320px / RTL logical properties & long-text resilience.
    pub rtl_and_stress: bool,
}

impl Default for AiStandardsConfig {
    fn default() -> Self {
        Self::from_lint_config(&LintConfig::default())
    }
}

impl AiStandardsConfig {
    /// Project a [`LintConfig`] into the flat AI Standards knobs.
    pub fn from_lint_config(cfg: &LintConfig) -> Self {
        let posture = match cfg.preset {
            LintPreset::Off | LintPreset::Relaxed => "freeform",
            LintPreset::Recommended => "crafted",
            LintPreset::Strict => "strict",
        }
        .to_string();

        let readability = if !cfg.check_wcag_contrast
            || cfg.effective_level("wcag-contrast", "app.pc") == LintLevel::Off
        {
            ContrastPolicy::Off
        } else {
            cfg.contrast_policy
        };

        let on = |rule: &str| cfg.effective_level(rule, "app.pc") != LintLevel::Off;

        Self {
            posture,
            readability,
            media_scrims: on("a11y-rendered-contrast"),
            focus_ergonomics: on("html-focus-visible")
                || on("a11y-focus-ring-visible")
                || on("html-icon-button-label"),
            optical_craft: on("optical-concentric-radius"),
            tokens_and_restraint: on("no-magic-color") || on("taste-no-emoji-icons"),
            rtl_and_stress: cfg.require_logical_properties || on("css-logical-properties"),
        }
    }

    /// Apply this flat AI Standards configuration onto a [`LintConfig`], preserving unrelated
    /// project architecture settings (`layers`, `overrides`, `locked_rules`, etc.).
    pub fn apply_to_lint_config(&self, cfg: &mut LintConfig) {
        cfg.preset = match self.posture.trim().to_ascii_lowercase().as_str() {
            "freeform" | "relaxed" => LintPreset::Relaxed,
            "strict" => LintPreset::Strict,
            _ => LintPreset::Recommended,
        };
        let enforce = if cfg.preset == LintPreset::Strict {
            LintLevel::Error
        } else {
            LintLevel::Warn
        };

        cfg.contrast_policy = self.readability;
        cfg.check_wcag_contrast = self.readability != ContrastPolicy::Off;
        set_or_clear_rule(
            cfg,
            "wcag-contrast",
            if self.readability == ContrastPolicy::Off {
                LintLevel::Off
            } else {
                enforce
            },
        );
        set_or_clear_rule(
            cfg,
            "a11y-rendered-contrast",
            if self.media_scrims && self.readability != ContrastPolicy::Off {
                enforce
            } else {
                LintLevel::Off
            },
        );
        for rule in [
            "html-focus-visible",
            "html-icon-button-label",
            "a11y-focus-ring-visible",
            "a11y-accessible-name",
            "a11y-nontext-contrast",
            "visual-touch-target",
        ] {
            set_or_clear_rule(
                cfg,
                rule,
                if self.focus_ergonomics {
                    enforce
                } else {
                    LintLevel::Off
                },
            );
        }
        set_or_clear_rule(
            cfg,
            "optical-concentric-radius",
            if self.optical_craft {
                LintLevel::Warn
            } else {
                LintLevel::Off
            },
        );
        for rule in ["no-magic-color", "no-magic-spacing", "prefer-mixin"] {
            set_or_clear_rule(
                cfg,
                rule,
                if self.tokens_and_restraint {
                    enforce
                } else {
                    LintLevel::Off
                },
            );
        }
        set_or_clear_rule(
            cfg,
            "taste-no-emoji-icons",
            if self.tokens_and_restraint {
                LintLevel::Warn
            } else {
                LintLevel::Off
            },
        );
        cfg.require_logical_properties = self.rtl_and_stress;
        set_or_clear_rule(
            cfg,
            "css-logical-properties",
            if self.rtl_and_stress {
                LintLevel::Warn
            } else {
                LintLevel::Off
            },
        );
    }

    /// Render the minimal `[paperclip.lint]` TOML section representing this configuration.
    pub fn to_toml_snippet(&self) -> String {
        let mut cfg = LintConfig::default();
        self.apply_to_lint_config(&mut cfg);
        let preset_str = match cfg.preset {
            LintPreset::Off => "off",
            LintPreset::Relaxed => "relaxed",
            LintPreset::Recommended => "recommended",
            LintPreset::Strict => "strict",
        };
        let mut lines = vec![
            "[paperclip.lint]".to_string(),
            format!("preset = \"{preset_str}\""),
            format!("contrast_policy = \"{}\"", cfg.contrast_policy.as_str()),
        ];
        if !cfg.check_wcag_contrast {
            lines.push("check_wcag_contrast = false".to_string());
        }
        if cfg.require_logical_properties {
            lines.push("require_logical_properties = true".to_string());
        }
        if !cfg.rules.is_empty() {
            lines.push(String::new());
            lines.push("[paperclip.lint.rules]".to_string());
            for (k, v) in &cfg.rules {
                lines.push(format!("\"{k}\" = \"{}\"", v.as_str()));
            }
        }
        lines.join("\n")
    }
}

fn set_or_clear_rule(cfg: &mut LintConfig, rule_id: &str, desired: LintLevel) {
    let default_level = lookup_rule_meta(rule_id)
        .map(|m| match cfg.preset {
            LintPreset::Off => LintLevel::Off,
            LintPreset::Relaxed => m.relaxed,
            LintPreset::Recommended => m.recommended,
            LintPreset::Strict => m.strict,
        })
        .unwrap_or(LintLevel::Off);
    if desired == default_level {
        cfg.rules.remove(rule_id);
    } else {
        cfg.rules.insert(rule_id.to_string(), desired);
    }
}

pub fn lookup_rule_meta(rule_id: &str) -> Option<&'static RuleMeta> {
    let bare = normalize_rule_id(rule_id);
    ALL_RULES.iter().find(|r| r.id == bare)
}
