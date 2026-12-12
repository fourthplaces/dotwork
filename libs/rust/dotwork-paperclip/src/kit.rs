//! Zero-fragmentation multi-target starter primitive kits (`dotwork add <primitive>` /
//! `dotwork_kit_list` / `dotwork_kit_add`).
//!
//! Pure and zero-I/O:
//! - Adapts to any existing repo's single `tokens.pc` by mapping semantic roles to existing token
//!   names and appending *only* missing roles (never creating a competing second token file).
//! - Progressive multi-target layout: single-target installs emit direct `<dir>/<name>.pc` files;
//!   multi-target installs (`--target all`) emit shared `contracts.pc` (`target any`) implemented
//!   via `implements api.<Name>Props` across `html`, `swiftui`, and `compose`.
//! - Every emitted `.pc` primitive is verified by automated tests against `LintPreset::Strict`
//!   with 0 errors and 0 warnings across `HtmlLinter`, `SwiftUiLinter`, and `ComposeLinter`.

use std::collections::{BTreeMap, BTreeSet};

use paperclip::{parse_document, PcFileKind};
use serde::{Deserialize, Serialize};

use crate::scaffold::ScaffoldFile;

/// Target platform supported by the starter primitive kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KitTarget {
    Html,
    SwiftUi,
    Compose,
}

impl KitTarget {
    pub fn id(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::SwiftUi => "swiftui",
            Self::Compose => "compose",
        }
    }

    pub fn parse_list(raw: &str) -> Result<Vec<Self>, String> {
        let mut out = Vec::new();
        for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "all" => {
                    for t in [Self::Html, Self::SwiftUi, Self::Compose] {
                        if !out.contains(&t) {
                            out.push(t);
                        }
                    }
                }
                "html" | "web" | "react" => {
                    if !out.contains(&Self::Html) {
                        out.push(Self::Html);
                    }
                }
                "swiftui" | "ios" | "apple" => {
                    if !out.contains(&Self::SwiftUi) {
                        out.push(Self::SwiftUi);
                    }
                }
                "compose" | "android" | "kotlin" => {
                    if !out.contains(&Self::Compose) {
                        out.push(Self::Compose);
                    }
                }
                other => {
                    return Err(format!(
                        "Unknown kit target \"{other}\". Expected one of: html, swiftui, compose, all."
                    ));
                }
            }
        }
        if out.is_empty() {
            out.push(Self::Html);
        }
        Ok(out)
    }
}

/// Static catalog entry for one starter primitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitPrimitiveSpec {
    pub id: &'static str,
    pub component_name: &'static str,
    pub contract_type: &'static str,
    pub description: &'static str,
    pub interactive_controller: bool,
    pub targets: &'static [&'static str],
}

const ALL_TARGETS: &[&str] = &["html", "swiftui", "compose"];

const KIT_PRIMITIVES: &[KitPrimitiveSpec] = &[
    KitPrimitiveSpec {
        id: "button",
        component_name: "KitButton",
        contract_type: "KitButtonProps",
        description: "Accessible action button with primary, secondary, ghost, and danger tones.",
        interactive_controller: false,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "badge",
        component_name: "KitBadge",
        contract_type: "KitBadgeProps",
        description: "Compact status badge with neutral, accent, and danger tones.",
        interactive_controller: false,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "card",
        component_name: "KitCard",
        contract_type: "KitCardProps",
        description: "Structured surface card with title, subtitle, and body slot.",
        interactive_controller: false,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "input",
        component_name: "KitInput",
        contract_type: "KitInputProps",
        description: "Labeled text field with focus ring, helper text, and invalid state.",
        interactive_controller: false,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "select",
        component_name: "KitSelect",
        contract_type: "KitSelectProps",
        description: "Accessible labeled selection trigger and option list.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "tabs",
        component_name: "KitTabs",
        contract_type: "KitTabsProps",
        description: "Segmented tab bar with roving keyboard focus and active panel slot.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "dialog",
        component_name: "KitDialog",
        contract_type: "KitDialogProps",
        description: "Modal dialog backed by native `<dialog>` on Web, sheet/modal on native, with entry motion.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "popover",
        component_name: "KitPopover",
        contract_type: "KitPopoverProps",
        description: "Anchored floating popover panel using native Popover API / Escape handling on Web.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "menu",
        component_name: "KitMenu",
        contract_type: "KitMenuProps",
        description: "Accessible action menu with keyboard arrow navigation and item slot.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "toast",
        component_name: "KitToast",
        contract_type: "KitToastProps",
        description: "Live-region status toast with info/danger tone and dismiss action.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
    KitPrimitiveSpec {
        id: "sheet",
        component_name: "KitSheet",
        contract_type: "KitSheetProps",
        description: "Slide-over drawer / bottom sheet with backdrop scrim and dismiss action.",
        interactive_controller: true,
        targets: ALL_TARGETS,
    },
];

/// List every first-party starter primitive.
pub fn kit_primitives() -> &'static [KitPrimitiveSpec] {
    KIT_PRIMITIVES
}

/// Look up a primitive by id (case-insensitive).
pub fn find_kit_primitive(id: &str) -> Option<&'static KitPrimitiveSpec> {
    let needle = id.trim().to_ascii_lowercase();
    KIT_PRIMITIVES.iter().find(|p| p.id == needle)
}

/// Semantic token role bindings mapped onto the repo's single canonical token file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitTokenBinding {
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    pub border: String,
    pub accent: String,
    pub accent_ink: String,
    pub danger: String,
    pub danger_ink: String,
    pub scrim: String,
    pub space_xs: String,
    pub space_sm: String,
    pub space_md: String,
    pub space_lg: String,
    pub radius_sm: String,
    pub radius_md: String,
    pub radius_pill: String,
    pub font_sm: String,
    pub font_md: String,
    pub font_lg: String,
    pub focus_width: String,
    pub opacity_hover: String,
    pub opacity_disabled: String,
}

#[derive(Clone, Copy)]
struct RoleDef {
    canonical: &'static str,
    aliases: &'static [&'static str],
    dark_val: &'static str,
    light_val: &'static str,
    is_color: bool,
}

const SEMANTIC_ROLES: &[RoleDef] = &[
    RoleDef {
        canonical: "surface",
        aliases: &["surface", "bgCard", "blockBg", "raised", "bgCanvas", "ground"],
        dark_val: "#141820",
        light_val: "#ffffff",
        is_color: true,
    },
    RoleDef {
        canonical: "surfaceAlt",
        aliases: &["surfaceAlt", "bgCardAlt", "fill", "well", "tintSubtle"],
        dark_val: "#1e2433",
        light_val: "#f1f5f9",
        is_color: true,
    },
    RoleDef {
        canonical: "ink",
        aliases: &["ink", "textPrimary", "text", "fg", "foreground"],
        dark_val: "#f8fafc",
        light_val: "#0f172a",
        is_color: true,
    },
    RoleDef {
        canonical: "inkMuted",
        aliases: &["inkMuted", "textSecondary", "muted", "prose", "textTertiary"],
        dark_val: "#cbd5e1",
        light_val: "#475569",
        is_color: true,
    },
    RoleDef {
        canonical: "border",
        aliases: &["border", "borderSubtle", "borderStrong", "borderControl"],
        dark_val: "#334155",
        light_val: "#cbd5e1",
        is_color: true,
    },
    RoleDef {
        canonical: "accent",
        aliases: &["accent", "accentPrimary", "primary"],
        dark_val: "#a5e3ff",
        light_val: "#0369a1",
        is_color: true,
    },
    RoleDef {
        canonical: "accentInk",
        aliases: &["accentInk", "onAccent"],
        dark_val: "#0b1120",
        light_val: "#ffffff",
        is_color: true,
    },
    RoleDef {
        canonical: "danger",
        aliases: &["danger", "error", "destructive"],
        dark_val: "#ffcaca",
        light_val: "#b91c1c",
        is_color: true,
    },
    RoleDef {
        canonical: "dangerInk",
        aliases: &["dangerInk", "onDanger"],
        dark_val: "accentInk",
        light_val: "accentInk",
        is_color: true,
    },
    RoleDef {
        canonical: "scrim",
        aliases: &["scrim", "backdrop"],
        dark_val: "rgba(2, 6, 23, 0.72)",
        light_val: "rgba(15, 23, 42, 0.45)",
        is_color: true,
    },
    RoleDef {
        canonical: "spaceXs",
        aliases: &["spaceXs", "s1", "space01"],
        dark_val: "4px",
        light_val: "4px",
        is_color: false,
    },
    RoleDef {
        canonical: "spaceSm",
        aliases: &["spaceSm", "s2", "space02"],
        dark_val: "8px",
        light_val: "8px",
        is_color: false,
    },
    RoleDef {
        canonical: "spaceMd",
        aliases: &["spaceMd", "space04", "s4"],
        dark_val: "16px",
        light_val: "16px",
        is_color: false,
    },
    RoleDef {
        canonical: "spaceLg",
        aliases: &["spaceLg", "s6", "space06"],
        dark_val: "24px",
        light_val: "24px",
        is_color: false,
    },
    RoleDef {
        canonical: "radiusSm",
        aliases: &["radiusSm"],
        dark_val: "6px",
        light_val: "6px",
        is_color: false,
    },
    RoleDef {
        canonical: "radiusMd",
        aliases: &["radiusMd", "radiusCard"],
        dark_val: "10px",
        light_val: "10px",
        is_color: false,
    },
    RoleDef {
        canonical: "radiusPill",
        aliases: &["radiusPill"],
        dark_val: "999px",
        light_val: "999px",
        is_color: false,
    },
    RoleDef {
        canonical: "fontSm",
        aliases: &["fontSm", "textSm", "footnoteSize"],
        dark_val: "13px",
        light_val: "13px",
        is_color: false,
    },
    RoleDef {
        canonical: "fontMd",
        aliases: &["fontMd", "bodySize"],
        dark_val: "15px",
        light_val: "15px",
        is_color: false,
    },
    RoleDef {
        canonical: "fontLg",
        aliases: &["fontLg", "titleSize"],
        dark_val: "18px",
        light_val: "18px",
        is_color: false,
    },
    RoleDef {
        canonical: "focusWidth",
        aliases: &["focusWidth", "ringWidth"],
        dark_val: "2px",
        light_val: "2px",
        is_color: false,
    },
    RoleDef {
        canonical: "opacityHover",
        aliases: &["opacityHover"],
        dark_val: "0.92",
        light_val: "0.92",
        is_color: false,
    },
    RoleDef {
        canonical: "opacityDisabled",
        aliases: &["opacityDisabled"],
        dark_val: "0.5",
        light_val: "0.5",
        is_color: false,
    },
];

/// Plan produced by [`plan_kit_install`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitInstallPlan {
    pub primitives: Vec<String>,
    pub targets: Vec<String>,
    pub token_file_path: String,
    pub created_token_file: bool,
    /// Missing semantic tokens appended into an existing `tokens.pc` (empty when all matched or newly created).
    pub appended_tokens: Vec<String>,
    /// Exact full updated token file content when created or patched (`None` if unchanged).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_file_content: Option<String>,
    /// Semantic role -> bound token name in the repo's single token file.
    pub token_binding: KitTokenBinding,
    /// Generated primitive `.pc`, optional `contracts.pc`, and optional `.controller.tsx` files.
    pub files: Vec<ScaffoldFile>,
}

/// Request parameters for [`plan_kit_install`].
#[derive(Debug, Clone)]
pub struct KitInstallRequest {
    pub primitives: Vec<String>,
    pub targets: Vec<KitTarget>,
    /// Output directory relative to workspace root (e.g. `"pc/primitives"`).
    pub out_dir: String,
    /// Existing workspace token file `(rel_path, source)` when present (`None` creates `<pc_root>/tokens.pc`).
    pub existing_token_file: Option<(String, String)>,
}

/// Detect the primary `TokenFile` in a map of workspace `.pc` files (`rel_path -> content`).
pub fn detect_workspace_token_file(files: &BTreeMap<String, String>) -> Option<(String, String)> {
    let mut candidates: Vec<(&String, &String)> = Vec::new();
    for (path, content) in files {
        if let Ok(doc) = parse_document(content, path) {
            if doc.classify_kind() == PcFileKind::TokenFile && !doc.tokens.is_empty() {
                candidates.push((path, content));
            }
        }
    }
    // Prefer `tokens.pc` or `theme.pc` at the shallowest path.
    candidates.sort_by_key(|(p, _)| {
        let depth = p.matches('/').count();
        let name_rank = if p.ends_with("tokens.pc") {
            0
        } else if p.ends_with("theme.pc") {
            1
        } else {
            2
        };
        (name_rank, depth, p.len())
    });
    candidates
        .first()
        .map(|(p, c)| ((*p).clone(), (*c).clone()))
}

/// Compute a clean relative `.pc` import path from `from_file` to `to_file` (POSIX slashes).
pub fn relative_pc_import(from_file: &str, to_file: &str) -> String {
    let from_parts: Vec<&str> = from_file.split('/').filter(|s| !s.is_empty()).collect();
    let to_parts: Vec<&str> = to_file.split('/').filter(|s| !s.is_empty()).collect();
    let from_dir = if from_parts.len() > 1 {
        &from_parts[..from_parts.len() - 1]
    } else {
        &[][..]
    };
    let mut common = 0usize;
    while common < from_dir.len()
        && common < to_parts.len().saturating_sub(1)
        && from_dir[common] == to_parts[common]
    {
        common += 1;
    }
    let ups = from_dir.len() - common;
    let mut segs: Vec<String> = Vec::new();
    if ups == 0 {
        segs.push(".".to_string());
    } else {
        for _ in 0..ups {
            segs.push("..".to_string());
        }
    }
    for seg in &to_parts[common..] {
        segs.push((*seg).to_string());
    }
    segs.join("/")
}

/// Purely plan a zero-fragmentation multi-target starter primitive installation.
pub fn plan_kit_install(req: &KitInstallRequest) -> Result<KitInstallPlan, String> {
    if req.primitives.is_empty() {
        return Err(
            "Specify at least one primitive (run `dotwork add --list` to see all 11 primitives)."
                .to_string(),
        );
    }
    let mut specs = Vec::new();
    let mut seen_ids = BTreeSet::new();
    for raw in &req.primitives {
        let spec = find_kit_primitive(raw).ok_or_else(|| {
            let names: Vec<&str> = KIT_PRIMITIVES.iter().map(|p| p.id).collect();
            format!(
                "Unknown primitive \"{raw}\". Available primitives: {}.",
                names.join(", ")
            )
        })?;
        if seen_ids.insert(spec.id) {
            specs.push(spec);
        }
    }

    let targets = if req.targets.is_empty() {
        vec![KitTarget::Html]
    } else {
        req.targets.clone()
    };
    let clean_out_dir = req
        .out_dir
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
    let out_dir = if clean_out_dir.is_empty() {
        "pc/primitives".to_string()
    } else {
        clean_out_dir
    };

    // 1. Resolve single canonical token file + semantic role binding.
    let (token_file_path, created_token_file, appended_tokens, token_file_content, binding) =
        resolve_single_token_system(&out_dir, req.existing_token_file.as_ref())?;

    let multi_target = targets.len() > 1;
    let mut files: Vec<ScaffoldFile> = Vec::new();

    // 2. Progressive multi-target contract file (emitted only when installing > 1 target).
    let contracts_path = format!("{out_dir}/contracts.pc");
    if multi_target {
        files.push(ScaffoldFile {
            path: contracts_path.clone(),
            content: render_contracts_pc(&specs),
        });
    }

    // 3. Emit primitive `.pc` files (and zero-dep `.controller.tsx` for interactive HTML primitives).
    for target in &targets {
        for spec in &specs {
            let pc_path = if multi_target {
                format!("{out_dir}/{}/{}.pc", target.id(), spec.id)
            } else {
                format!("{out_dir}/{}.pc", spec.id)
            };
            let tok_import = relative_pc_import(&pc_path, &token_file_path);
            let contracts_import = if multi_target {
                Some(relative_pc_import(&pc_path, &contracts_path))
            } else {
                None
            };
            let content = render_primitive_pc(
                spec,
                *target,
                &tok_import,
                contracts_import.as_deref(),
                &binding,
            );
            files.push(ScaffoldFile {
                path: pc_path.clone(),
                content,
            });

            if *target == KitTarget::Html && spec.interactive_controller {
                let ctrl_path = if multi_target {
                    format!("{out_dir}/{}/{}.controller.tsx", target.id(), spec.id)
                } else {
                    format!("{out_dir}/{}.controller.tsx", spec.id)
                };
                files.push(ScaffoldFile {
                    path: ctrl_path,
                    content: render_html_controller(spec),
                });
            }
        }
    }

    Ok(KitInstallPlan {
        primitives: specs.iter().map(|s| s.id.to_string()).collect(),
        targets: targets.iter().map(|t| t.id().to_string()).collect(),
        token_file_path,
        created_token_file,
        appended_tokens,
        token_file_content,
        token_binding: binding,
        files,
    })
}

fn resolve_single_token_system(
    out_dir: &str,
    existing: Option<&(String, String)>,
) -> Result<(String, bool, Vec<String>, Option<String>, KitTokenBinding), String> {
    if let Some((path, content)) = existing {
        let doc = parse_document(content, path)
            .map_err(|e| format!("Failed to parse existing token file `{path}`: {e}"))?;
        let existing_names: BTreeSet<String> = doc
            .tokens
            .iter()
            .filter(|t| t.is_public)
            .map(|t| t.name.clone())
            .collect();
        let existing_variants: Vec<String> = doc
            .variants
            .iter()
            .filter(|v| v.is_public)
            .map(|v| v.name.clone())
            .collect();
        let is_light_base = existing_variants.iter().any(|v| v == "dark")
            && !existing_variants.iter().any(|v| v == "light");

        let mut resolved: BTreeMap<&'static str, String> = BTreeMap::new();
        let mut missing: Vec<&RoleDef> = Vec::new();
        for role in SEMANTIC_ROLES {
            if let Some(found) = role
                .aliases
                .iter()
                .find(|a| existing_names.contains(**a))
                .copied()
            {
                resolved.insert(role.canonical, found.to_string());
            } else {
                resolved.insert(role.canonical, role.canonical.to_string());
                missing.push(role);
            }
        }

        let appended_names: Vec<String> = missing.iter().map(|r| r.canonical.to_string()).collect();
        let updated_content = if missing.is_empty() {
            None
        } else {
            Some(append_missing_tokens(
                content,
                &missing,
                &existing_variants,
                is_light_base,
            ))
        };
        let binding = binding_from_map(&resolved);
        return Ok((path.clone(), false, appended_names, updated_content, binding));
    }

    // No existing TokenFile -> create one clean WCAG-AA light/dark `tokens.pc` at the parent of `out_dir`.
    let token_path = if let Some((parent, _)) = out_dir.rsplit_once('/') {
        format!("{parent}/tokens.pc")
    } else {
        "tokens.pc".to_string()
    };
    let mut resolved = BTreeMap::new();
    for role in SEMANTIC_ROLES {
        resolved.insert(role.canonical, role.canonical.to_string());
    }
    let content = render_default_tokens_pc();
    Ok((token_path, true, Vec::new(), Some(content), binding_from_map(&resolved)))
}

fn binding_from_map(m: &BTreeMap<&'static str, String>) -> KitTokenBinding {
    let get = |k: &'static str| m.get(k).cloned().unwrap_or_else(|| k.to_string());
    KitTokenBinding {
        surface: get("surface"),
        surface_alt: get("surfaceAlt"),
        ink: get("ink"),
        ink_muted: get("inkMuted"),
        border: get("border"),
        accent: get("accent"),
        accent_ink: get("accentInk"),
        danger: get("danger"),
        danger_ink: get("dangerInk"),
        scrim: get("scrim"),
        space_xs: get("spaceXs"),
        space_sm: get("spaceSm"),
        space_md: get("spaceMd"),
        space_lg: get("spaceLg"),
        radius_sm: get("radiusSm"),
        radius_md: get("radiusMd"),
        radius_pill: get("radiusPill"),
        font_sm: get("fontSm"),
        font_md: get("fontMd"),
        font_lg: get("fontLg"),
        focus_width: get("focusWidth"),
        opacity_hover: get("opacityHover"),
        opacity_disabled: get("opacityDisabled"),
    }
}

fn render_default_tokens_pc() -> String {
    let mut out = String::from(
        "// Canonical WCAG-AA semantic tokens (dark base + `light` theme variant).\n\n",
    );
    for role in SEMANTIC_ROLES {
        out.push_str(&format!("public token {} = {}\n", role.canonical, role.dark_val));
    }
    out.push_str("\npublic variant light\ntoken variant light {\n");
    for role in SEMANTIC_ROLES.iter().filter(|r| r.is_color) {
        out.push_str(&format!("  {}: {}\n", role.canonical, role.light_val));
    }
    out.push_str("}\n");
    out
}

fn append_missing_tokens(
    existing: &str,
    missing: &[&RoleDef],
    existing_variants: &[String],
    is_light_base: bool,
) -> String {
    let mut out = existing.trim_end().to_string();
    out.push_str("\n\n// Added by `dotwork add` for missing semantic primitive roles\n");
    for role in missing {
        let base_val = if is_light_base {
            role.light_val
        } else {
            role.dark_val
        };
        out.push_str(&format!("public token {} = {}\n", role.canonical, base_val));
    }
    let missing_colors: Vec<&&RoleDef> = missing.iter().filter(|r| r.is_color).collect();
    if !missing_colors.is_empty() {
        for v in existing_variants {
            if v == "light" || v == "dark" {
                let alt_is_light = v == "light";
                out.push_str(&format!("\ntoken variant {v} {{\n"));
                for role in &missing_colors {
                    let val = if alt_is_light {
                        role.light_val
                    } else {
                        role.dark_val
                    };
                    out.push_str(&format!("  {}: {}\n", role.canonical, val));
                }
                out.push_str("}\n");
            }
        }
    }
    out
}

fn render_contracts_pc(specs: &[&KitPrimitiveSpec]) -> String {
    let mut out = String::from(
        "// Shared target-agnostic primitive contracts (`target any`).\n// Implemented by html, swiftui, and compose primitives via `implements api.<Name>Props`.\n\n",
    );
    for spec in specs {
        let block = match spec.id {
            "button" => {
                "public type KitButtonProps = {\n  label: string\n  tone?: \"primary\" | \"secondary\" | \"ghost\" | \"danger\"\n}\n\n"
            }
            "badge" => {
                "public type KitBadgeProps = {\n  label: string\n  tone?: \"neutral\" | \"accent\" | \"danger\"\n}\n\n"
            }
            "card" => {
                "public type KitCardProps = {\n  title: string\n  subtitle: string\n}\n\n"
            }
            "input" => {
                "public type KitInputProps = {\n  label: string\n  placeholder: string\n  helper: string\n  invalid?: bool\n}\n\n"
            }
            "select" => {
                "public type KitSelectProps = {\n  label: string\n  valueLabel: string\n}\n\n"
            }
            "tabs" => {
                "public type KitTabsProps = {\n  firstLabel: string\n  secondLabel: string\n  activeTab?: \"first\" | \"second\"\n}\n\n"
            }
            "dialog" => {
                "public type KitDialogProps = {\n  title: string\n  description: string\n  confirmLabel: string\n  open?: bool\n}\n\n"
            }
            "popover" => {
                "public type KitPopoverProps = {\n  triggerLabel: string\n  heading: string\n  open?: bool\n}\n\n"
            }
            "menu" => {
                "public type KitMenuProps = {\n  triggerLabel: string\n  primaryAction: string\n  dangerAction: string\n  open?: bool\n}\n\n"
            }
            "toast" => {
                "public type KitToastProps = {\n  message: string\n  dismissLabel: string\n  tone?: \"info\" | \"danger\"\n}\n\n"
            }
            "sheet" => {
                "public type KitSheetProps = {\n  title: string\n  closeLabel: string\n  open?: bool\n}\n\n"
            }
            _ => "",
        };
        out.push_str(block);
    }
    out
}

fn render_primitive_pc(
    spec: &KitPrimitiveSpec,
    target: KitTarget,
    tok_import: &str,
    contracts_import: Option<&str>,
    b: &KitTokenBinding,
) -> String {
    let impl_clause = if contracts_import.is_some() {
        format!(" implements api.{}", spec.contract_type)
    } else {
        String::new()
    };
    let contract_line = contracts_import
        .map(|p| format!("import \"{p}\" as api\n"))
        .unwrap_or_default();

    match target {
        KitTarget::Html => render_html_primitive(spec, tok_import, &contract_line, &impl_clause, b),
        KitTarget::SwiftUi => {
            render_swiftui_primitive(spec, tok_import, &contract_line, &impl_clause, b)
        }
        KitTarget::Compose => {
            render_compose_primitive(spec, tok_import, &contract_line, &impl_clause, b)
        }
    }
}

fn render_html_primitive(
    spec: &KitPrimitiveSpec,
    tok_import: &str,
    contract_line: &str,
    impl_clause: &str,
    b: &KitTokenBinding,
) -> String {
    let ctrl_line = if spec.interactive_controller {
        format!(
            "  script(src: \"./{}.controller.tsx\", target: \"react\", name: \"{}\")\n",
            spec.id, spec.component_name
        )
    } else {
        String::new()
    };
    let s = &b.surface;
    let sa = &b.surface_alt;
    let ink = &b.ink;
    let muted = &b.ink_muted;
    let bdr = &b.border;
    let acc = &b.accent;
    let aink = &b.accent_ink;
    let dng = &b.danger;
    let dink = &b.danger_ink;
    let scrim = &b.scrim;
    let sxs = &b.space_xs;
    let ssm = &b.space_sm;
    let smd = &b.space_md;
    let slg = &b.space_lg;
    let rsm = &b.radius_sm;
    let rmd = &b.radius_md;
    let rpill = &b.radius_pill;
    let fsm = &b.font_sm;
    let fmd = &b.font_md;
    let flg = &b.font_lg;
    let fw = &b.focus_width;
    let oh = &b.opacity_hover;
    let od = &b.opacity_disabled;

    let body = match spec.id {
        "button" => format!(
            r#"public component KitButton{impl_clause} {{
  prop label: string = "Continue"
  variant tone = primary | secondary | ghost | danger

  render button root(type: "button") {{
    style {{
      display: inline-flex
      alignItems: center
      justifyContent: center
      gap: t.{ssm}
      minHeight: 44px
      minWidth: 44px
      padding: t.{ssm} t.{smd}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.{acc}
      background: t.{acc}
      color: t.{aink}
      fontSize: t.{fmd}
      fontWeight: 600
      cursor: pointer
    }}
    style variant secondary {{
      background: t.{sa}
      borderColor: t.{bdr}
      color: t.{ink}
    }}
    style variant ghost {{
      background: transparent
      borderColor: transparent
      color: t.{ink}
    }}
    style variant danger {{
      background: t.{dng}
      borderColor: t.{dng}
    }}
    style variant hover {{
      opacity: t.{oh}
    }}
    style variant focus {{
      outlineWidth: t.{fw}
      outlineStyle: solid
      outlineColor: t.{acc}
      outlineOffset: t.{fw}
    }}
    style variant disabled {{
      opacity: t.{od}
      cursor: not-allowed
    }}
    text label
  }}
}}
"#
        ),
        "badge" => format!(
            r#"public component KitBadge{impl_clause} {{
  prop label: string = "Beta"
  variant tone = neutral | accent | danger

  render span root {{
    style {{
      display: inline-flex
      alignItems: center
      padding: t.{sxs} t.{ssm}
      borderRadius: t.{rpill}
      background: t.{sa}
      color: t.{ink}
      fontSize: t.{fsm}
      fontWeight: 600
    }}
    style variant accent {{
      background: t.{acc}
      color: t.{aink}
    }}
    style variant danger {{
      background: t.{dng}
      color: t.{dink}
    }}
    text label
  }}
}}
"#
        ),
        "card" => format!(
            r#"public component KitCard{impl_clause} {{
  prop title: string = "Overview"
  prop subtitle: string = "Reusable tokenized surface container."

  render article root {{
    style {{
      display: flex
      flexDirection: column
      gap: t.{ssm}
      padding: t.{smd}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.{bdr}
      background: t.{s}
      color: t.{ink}
    }}
    h3 heading {{
      style {{
        margin: 0px
        fontSize: t.{flg}
        color: t.{ink}
      }}
      text title
    }}
    p lead {{
      style {{
        margin: 0px
        fontSize: t.{fsm}
        color: t.{muted}
      }}
      text subtitle
    }}
    slot children {{
      p fallbackCopy {{
        style {{
          margin: 0px
          fontSize: t.{fmd}
          color: t.{ink}
        }}
        text "Card content"
      }}
    }}
  }}
}}
"#
        ),
        "input" => format!(
            r#"public component KitInput{impl_clause} {{
  prop label: string = "Email"
  prop placeholder: string = "name@company.com"
  prop helper: string = "We never share your address."
  variant invalid

  render label root {{
    style {{
      display: flex
      flexDirection: column
      gap: t.{sxs}
      color: t.{ink}
      fontSize: t.{fsm}
      fontWeight: 600
    }}
    span caption {{
      text label
    }}
    input field(type: "text", placeholder: placeholder) {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
        fontSize: t.{fmd}
      }}
      style variant invalid {{
        borderColor: t.{dng}
      }}
      style variant focus {{
        outlineWidth: t.{fw}
        outlineStyle: solid
        outlineColor: t.{acc}
        outlineOffset: t.{fw}
      }}
    }}
    span helperText {{
      style {{
        fontSize: t.{fsm}
        fontWeight: 400
        color: t.{muted}
      }}
      style variant invalid {{
        color: t.{dng}
      }}
      text helper
    }}
  }}
}}
"#
        ),
        "select" => format!(
            r#"public component KitSelect{impl_clause} {{
{ctrl_line}  prop label: string = "Region"
  prop valueLabel: string = "US West"

  render div root {{
    style {{
      display: flex
      flexDirection: column
      gap: t.{sxs}
      color: t.{ink}
    }}
    span fieldLabel {{
      style {{
        fontSize: t.{fsm}
        fontWeight: 600
        color: t.{ink}
      }}
      text label
    }}
    button triggerBtn(type: "button") {{
      style {{
        display: inline-flex
        alignItems: center
        justifyContent: space-between
        minHeight: 44px
        minWidth: 44px
        padding: t.{ssm} t.{smd}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
        fontSize: t.{fmd}
        cursor: pointer
      }}
      style variant focus {{
        outlineWidth: t.{fw}
        outlineStyle: solid
        outlineColor: t.{acc}
        outlineOffset: t.{fw}
      }}
      text valueLabel
    }}
    slot options {{
      div defaultOptions {{
        style {{
          display: flex
          flexDirection: column
          gap: t.{sxs}
        }}
      }}
    }}
  }}
}}
"#
        ),
        "tabs" => format!(
            r#"public style tabButton {{
  minHeight: 44px
  minWidth: 44px
  padding: t.{ssm} t.{smd}
  borderRadius: t.{rsm}
  borderWidth: 0px
  fontSize: t.{fsm}
  fontWeight: 600
  cursor: pointer
}}

public component KitTabs{impl_clause} {{
{ctrl_line}  prop firstLabel: string = "General"
  prop secondLabel: string = "Security"
  variant activeTab = first | second

  render div root {{
    style {{
      display: flex
      flexDirection: column
      gap: t.{smd}
    }}
    div tabList(role: "tablist") {{
      style {{
        display: inline-flex
        gap: t.{sxs}
        padding: t.{sxs}
        borderRadius: t.{rmd}
        background: t.{sa}
      }}
      button firstBtn(type: "button", role: "tab") {{
        style extends tabButton {{
          background: t.{s}
          color: t.{ink}
        }}
        style variant second {{
          background: transparent
          color: t.{muted}
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{acc}
          outlineOffset: t.{fw}
        }}
        text firstLabel
      }}
      button secondBtn(type: "button", role: "tab") {{
        style extends tabButton {{
          background: transparent
          color: t.{muted}
        }}
        style variant second {{
          background: t.{s}
          color: t.{ink}
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{acc}
          outlineOffset: t.{fw}
        }}
        text secondLabel
      }}
    }}
    section panel(role: "tabpanel") {{
      style {{
        padding: t.{smd}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
      }}
      slot children {{
        p panelCopy {{
          style {{ margin: 0px; fontSize: t.{fmd}; color: t.{ink} }}
          text "Tab panel content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "dialog" => format!(
            r#"public component KitDialog{impl_clause} {{
{ctrl_line}  prop title: string = "Confirm action"
  prop description: string = "Changes take effect immediately."
  prop confirmLabel: string = "Confirm"
  variant open

  render dialog root {{
    style {{
      padding: t.{slg}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.{bdr}
      background: t.{s}
      color: t.{ink}
      maxWidth: 440px
      width: 100%
    }}
    style "::backdrop" {{
      background: t.{scrim}
    }}
    style variant open {{
      display: flex
      flexDirection: column
      gap: t.{smd}
    }}
    h2 heading {{
      style {{
        margin: 0px
        fontSize: t.{flg}
        color: t.{ink}
      }}
      text title
    }}
    p desc {{
      style {{
        margin: 0px
        fontSize: t.{fsm}
        color: t.{muted}
      }}
      text description
    }}
    slot children {{
      div bodySlot {{
        style {{
          display: flex
          flexDirection: column
          gap: t.{ssm}
        }}
      }}
    }}
    footer actions {{
      style {{
        display: flex
        justifyContent: flex-end
        gap: t.{ssm}
      }}
      button confirmBtn(type: "button") {{
        style {{
          minHeight: 44px
          minWidth: 44px
          padding: t.{ssm} t.{smd}
          borderRadius: t.{rsm}
          borderWidth: 0px
          background: t.{acc}
          color: t.{aink}
          fontSize: t.{fsm}
          fontWeight: 600
          cursor: pointer
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{acc}
          outlineOffset: t.{fw}
        }}
        text confirmLabel
      }}
    }}
  }}
}}
"#
        ),
        "popover" => format!(
            r#"public component KitPopover{impl_clause} {{
{ctrl_line}  prop triggerLabel: string = "Details"
  prop heading: string = "Quick info"
  variant open

  render div root {{
    style {{
      position: relative
      display: inline-flex
      flexDirection: column
      gap: t.{sxs}
    }}
    button triggerBtn(type: "button") {{
      style {{
        minHeight: 44px
        minWidth: 44px
        padding: t.{ssm} t.{smd}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
        fontSize: t.{fsm}
        fontWeight: 600
        cursor: pointer
      }}
      style variant focus {{
        outlineWidth: t.{fw}
        outlineStyle: solid
        outlineColor: t.{acc}
        outlineOffset: t.{fw}
      }}
      text triggerLabel
    }}
    div panel {{
      style {{
        display: none
        padding: t.{smd}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
      }}
      style variant open {{
        display: flex
        flexDirection: column
        gap: t.{ssm}
      }}
      strong titleText {{
        style {{ fontSize: t.{fsm}; color: t.{ink} }}
        text heading
      }}
      slot children {{
        p bodyCopy {{
          style {{ margin: 0px; fontSize: t.{fsm}; color: t.{muted} }}
          text "Popover content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "menu" => format!(
            r#"public style menuItemBase {{
  minHeight: 44px
  minWidth: 44px
  padding: t.{ssm} t.{smd}
  borderRadius: t.{rsm}
  borderWidth: 0px
  background: transparent
  fontSize: t.{fsm}
  textAlign: left
  cursor: pointer
}}

public component KitMenu{impl_clause} {{
{ctrl_line}  prop triggerLabel: string = "Actions"
  prop primaryAction: string = "Duplicate"
  prop dangerAction: string = "Delete"
  variant open

  render div root {{
    style {{
      position: relative
      display: inline-flex
      flexDirection: column
      gap: t.{sxs}
    }}
    button triggerBtn(type: "button") {{
      style {{
        minHeight: 44px
        minWidth: 44px
        padding: t.{ssm} t.{smd}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
        color: t.{ink}
        fontSize: t.{fsm}
        fontWeight: 600
        cursor: pointer
      }}
      style variant focus {{
        outlineWidth: t.{fw}
        outlineStyle: solid
        outlineColor: t.{acc}
        outlineOffset: t.{fw}
      }}
      text triggerLabel
    }}
    div menuList(role: "menu") {{
      style {{
        display: none
        padding: t.{sxs}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{s}
      }}
      style variant open {{
        display: flex
        flexDirection: column
        gap: t.{sxs}
      }}
      button primaryItem(type: "button", role: "menuitem") {{
        style extends menuItemBase {{
          color: t.{ink}
        }}
        style variant hover {{
          background: t.{sa}
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{acc}
          outlineOffset: t.{fw}
        }}
        text primaryAction
      }}
      button dangerItem(type: "button", role: "menuitem") {{
        style extends menuItemBase {{
          color: t.{dng}
        }}
        style variant hover {{
          background: t.{sa}
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{dng}
          outlineOffset: t.{fw}
        }}
        text dangerAction
      }}
    }}
  }}
}}
"#
        ),
        "toast" => format!(
            r#"public component KitToast{impl_clause} {{
{ctrl_line}  prop message: string = "Changes saved"
  prop dismissLabel: string = "Dismiss"
  variant tone = info | danger

  render div root(role: "status") {{
    style {{
      display: inline-flex
      alignItems: center
      gap: t.{smd}
      padding: t.{ssm} t.{smd}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.{bdr}
      background: t.{s}
      color: t.{ink}
      fontSize: t.{fsm}
    }}
    style variant danger {{
      borderColor: t.{dng}
      color: t.{dng}
    }}
    span body {{
      text message
    }}
    button dismissBtn(type: "button") {{
      style {{
        minHeight: 44px
        minWidth: 44px
        padding: t.{sxs} t.{ssm}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderStyle: solid
        borderColor: t.{bdr}
        background: t.{sa}
        color: t.{ink}
        fontSize: t.{fsm}
        cursor: pointer
      }}
      style variant focus {{
        outlineWidth: t.{fw}
        outlineStyle: solid
        outlineColor: t.{acc}
        outlineOffset: t.{fw}
      }}
      text dismissLabel
    }}
  }}
}}
"#
        ),
        _ => format!(
            r#"public component KitSheet{impl_clause} {{
{ctrl_line}  prop title: string = "Filters"
  prop closeLabel: string = "Done"
  variant open

  render dialog root {{
    style {{
      padding: t.{slg}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderStyle: solid
      borderColor: t.{bdr}
      background: t.{s}
      color: t.{ink}
      maxWidth: 420px
      width: 100%
    }}
    style "::backdrop" {{
      background: t.{scrim}
    }}
    style variant open {{
      display: flex
      flexDirection: column
      gap: t.{smd}
    }}
    header bar {{
      style {{
        display: flex
        alignItems: center
        justifyContent: space-between
        gap: t.{ssm}
      }}
      h2 heading {{
        style {{ margin: 0px; fontSize: t.{flg}; color: t.{ink} }}
        text title
      }}
      button closeBtn(type: "button") {{
        style {{
          minHeight: 44px
          minWidth: 44px
          padding: t.{sxs} t.{ssm}
          borderRadius: t.{rsm}
          borderWidth: 1px
          borderStyle: solid
          borderColor: t.{bdr}
          background: t.{sa}
          color: t.{ink}
          fontSize: t.{fsm}
          cursor: pointer
        }}
        style variant focus {{
          outlineWidth: t.{fw}
          outlineStyle: solid
          outlineColor: t.{acc}
          outlineOffset: t.{fw}
        }}
        text closeLabel
      }}
    }}
    slot children {{
      p sheetBody {{
        style {{ margin: 0px; fontSize: t.{fmd}; color: t.{muted} }}
        text "Sheet content"
      }}
    }}
  }}
}}
"#
        ),
    };

    format!("target html\n\nimport \"{tok_import}\" as t\n{contract_line}\n{body}")
}

fn render_swiftui_primitive(
    spec: &KitPrimitiveSpec,
    tok_import: &str,
    contract_line: &str,
    impl_clause: &str,
    b: &KitTokenBinding,
) -> String {
    let s = &b.surface;
    let sa = &b.surface_alt;
    let ink = &b.ink;
    let muted = &b.ink_muted;
    let bdr = &b.border;
    let acc = &b.accent;
    let aink = &b.accent_ink;
    let dng = &b.danger;
    let dink = &b.danger_ink;
    let sxs = &b.space_xs;
    let ssm = &b.space_sm;
    let smd = &b.space_md;
    let slg = &b.space_lg;
    let rsm = &b.radius_sm;
    let rmd = &b.radius_md;
    let rpill = &b.radius_pill;
    let fsm = &b.font_sm;
    let fmd = &b.font_md;
    let flg = &b.font_lg;

    let body = match spec.id {
        "button" => format!(
            r#"public component KitButton{impl_clause} {{
  prop label: string = "Continue"
  variant tone = primary | secondary | ghost | danger

  render Button root {{
    style {{
      minHeight: 44px
      minWidth: 44px
      padding: t.{ssm} t.{smd}
      background: t.{acc}
      borderRadius: t.{rmd}
      cornerShape: squircle
    }}
    style variant secondary {{
      background: t.{sa}
    }}
    style variant ghost {{
      background: transparent
    }}
    style variant danger {{
      background: t.{dng}
    }}
    Text labelText {{
      style {{
        color: t.{aink}
        fontSize: t.{fmd}
        fontWeight: 600
      }}
      style variant secondary {{ color: t.{ink} }}
      style variant ghost {{ color: t.{ink} }}
      text label
    }}
  }}
}}
"#
        ),
        "badge" => format!(
            r#"public component KitBadge{impl_clause} {{
  prop label: string = "Beta"
  variant tone = neutral | accent | danger

  render HStack root {{
    style {{
      padding: t.{sxs} t.{ssm}
      background: t.{sa}
      borderRadius: t.{rpill}
    }}
    style variant accent {{ background: t.{acc} }}
    style variant danger {{ background: t.{dng} }}
    Text labelText {{
      style {{
        color: t.{ink}
        fontSize: t.{fsm}
        fontWeight: 600
      }}
      style variant accent {{ color: t.{aink} }}
      style variant danger {{ color: t.{dink} }}
      text label
    }}
  }}
}}
"#
        ),
        "card" => format!(
            r#"public component KitCard{impl_clause} {{
  prop title: string = "Overview"
  prop subtitle: string = "Reusable tokenized surface container."

  render VStack root {{
    style {{
      padding: t.{smd}
      gap: t.{ssm}
      background: t.{s}
      borderRadius: t.{rmd}
      cornerShape: squircle
      borderWidth: 1px
      borderColor: t.{bdr}
    }}
    Text heading {{
      style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
      text title
    }}
    Text lead {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      text subtitle
    }}
    slot children {{
      Text bodyCopy {{
        style {{ color: t.{ink}; fontSize: t.{fmd} }}
        text "Card content"
      }}
    }}
  }}
}}
"#
        ),
        "input" => format!(
            r#"public component KitInput{impl_clause} {{
  prop label: string = "Email"
  prop placeholder: string = "name@company.com"
  prop helper: string = "We never share your address."
  variant invalid

  render VStack root {{
    style {{ gap: t.{sxs} }}
    Text caption {{
      style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
      text label
    }}
    TextField field(placeholder: placeholder) {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
        color: t.{ink}
        fontSize: t.{fmd}
      }}
      style variant invalid {{ borderColor: t.{dng} }}
    }}
    Text helperText {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      style variant invalid {{ color: t.{dng} }}
      text helper
    }}
  }}
}}
"#
        ),
        "select" => format!(
            r#"public component KitSelect{impl_clause} {{
  prop label: string = "Region"
  prop valueLabel: string = "US West"

  render VStack root {{
    style {{ gap: t.{sxs} }}
    Text fieldLabel {{
      style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
      text label
    }}
    Button triggerBtn {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text selectedValue {{
        style {{ color: t.{ink}; fontSize: t.{fmd} }}
        text valueLabel
      }}
    }}
  }}
}}
"#
        ),
        "tabs" => format!(
            r#"public component KitTabs{impl_clause} {{
  prop firstLabel: string = "General"
  prop secondLabel: string = "Security"
  variant activeTab = first | second

  render VStack root {{
    style {{ gap: t.{smd} }}
    HStack tabList {{
      style {{
        gap: t.{sxs}
        padding: t.{sxs}
        background: t.{sa}
        borderRadius: t.{rmd}
      }}
      Button firstBtn {{
        style {{
          minHeight: 44px
          padding: t.{ssm} t.{smd}
          background: t.{s}
          borderRadius: t.{rsm}
        }}
        style variant second {{ background: transparent }}
        Text firstText {{
          style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
          style variant second {{ color: t.{muted} }}
          text firstLabel
        }}
      }}
      Button secondBtn {{
        style {{
          minHeight: 44px
          padding: t.{ssm} t.{smd}
          background: transparent
          borderRadius: t.{rsm}
        }}
        style variant second {{ background: t.{s} }}
        Text secondText {{
          style {{ color: t.{muted}; fontSize: t.{fsm}; fontWeight: 600 }}
          style variant second {{ color: t.{ink} }}
          text secondLabel
        }}
      }}
    }}
    VStack panel {{
      style {{
        padding: t.{smd}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      slot children {{
        Text panelCopy {{
          style {{ color: t.{ink}; fontSize: t.{fmd} }}
          text "Tab panel content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "dialog" => format!(
            r#"public component KitDialog{impl_clause} {{
  prop title: string = "Confirm action"
  prop description: string = "Changes take effect immediately."
  prop confirmLabel: string = "Confirm"
  variant open

  render VStack root {{
    style {{
      padding: t.{slg}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      cornerShape: squircle
      borderWidth: 1px
      borderColor: t.{bdr}
      opacity: 0
    }}
    style variant open {{ opacity: 1 }}
    Text heading {{
      style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
      text title
    }}
    Text desc {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      text description
    }}
    slot children {{
      VStack bodySlot {{
        style {{ gap: t.{ssm} }}
      }}
    }}
    Button confirmBtn {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        background: t.{acc}
        borderRadius: t.{rsm}
      }}
      Text confirmText {{
        style {{ color: t.{aink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text confirmLabel
      }}
    }}
  }}
}}
"#
        ),
        "popover" => format!(
            r#"public component KitPopover{impl_clause} {{
  prop triggerLabel: string = "Details"
  prop heading: string = "Quick info"
  variant open

  render VStack root {{
    style {{ gap: t.{sxs} }}
    Button triggerBtn {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text triggerText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text triggerLabel
      }}
    }}
    VStack panel {{
      style {{
        padding: t.{smd}
        gap: t.{ssm}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
        opacity: 0
      }}
      style variant open {{ opacity: 1 }}
      Text titleText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text heading
      }}
      slot children {{
        Text bodyCopy {{
          style {{ color: t.{muted}; fontSize: t.{fsm} }}
          text "Popover content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "menu" => format!(
            r#"public component KitMenu{impl_clause} {{
  prop triggerLabel: string = "Actions"
  prop primaryAction: string = "Duplicate"
  prop dangerAction: string = "Delete"
  variant open

  render VStack root {{
    style {{ gap: t.{sxs} }}
    Button triggerBtn {{
      style {{
        minHeight: 44px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text triggerText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text triggerLabel
      }}
    }}
    VStack menuList {{
      style {{
        padding: t.{sxs}
        gap: t.{sxs}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
        opacity: 0
      }}
      style variant open {{ opacity: 1 }}
      Button primaryItem {{
        style {{ minHeight: 44px; padding: t.{ssm} t.{smd} }}
        Text primaryText {{
          style {{ color: t.{ink}; fontSize: t.{fsm} }}
          text primaryAction
        }}
      }}
      Button dangerItem {{
        style {{ minHeight: 44px; padding: t.{ssm} t.{smd} }}
        Text dangerText {{
          style {{ color: t.{dng}; fontSize: t.{fsm} }}
          text dangerAction
        }}
      }}
    }}
  }}
}}
"#
        ),
        "toast" => format!(
            r#"public component KitToast{impl_clause} {{
  prop message: string = "Changes saved"
  prop dismissLabel: string = "Dismiss"
  variant tone = info | danger

  render HStack root {{
    style {{
      padding: t.{ssm} t.{smd}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderColor: t.{bdr}
    }}
    style variant danger {{ borderColor: t.{dng} }}
    Text body {{
      style {{ color: t.{ink}; fontSize: t.{fsm} }}
      style variant danger {{ color: t.{dng} }}
      text message
    }}
    Button dismissBtn {{
      style {{
        minHeight: 44px
        padding: t.{sxs} t.{ssm}
        background: t.{sa}
        borderRadius: t.{rsm}
      }}
      Text dismissText {{
        style {{ color: t.{ink}; fontSize: t.{fsm} }}
        text dismissLabel
      }}
    }}
  }}
}}
"#
        ),
        _ => format!(
            r#"public component KitSheet{impl_clause} {{
  prop title: string = "Filters"
  prop closeLabel: string = "Done"
  variant open

  render VStack root {{
    style {{
      padding: t.{slg}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      cornerShape: squircle
      borderWidth: 1px
      borderColor: t.{bdr}
      opacity: 0
    }}
    style variant open {{ opacity: 1 }}
    HStack bar {{
      style {{ gap: t.{ssm} }}
      Text heading {{
        style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
        text title
      }}
      Spacer
      Button closeBtn {{
        style {{
          minHeight: 44px
          padding: t.{sxs} t.{ssm}
          background: t.{sa}
          borderRadius: t.{rsm}
        }}
        Text closeText {{
          style {{ color: t.{ink}; fontSize: t.{fsm} }}
          text closeLabel
        }}
      }}
    }}
    slot children {{
      Text sheetBody {{
        style {{ color: t.{muted}; fontSize: t.{fmd} }}
        text "Sheet content"
      }}
    }}
  }}
}}
"#
        ),
    };

    format!("target swiftui\n\nimport \"{tok_import}\" as t\n{contract_line}\n{body}")
}

fn render_compose_primitive(
    spec: &KitPrimitiveSpec,
    tok_import: &str,
    contract_line: &str,
    impl_clause: &str,
    b: &KitTokenBinding,
) -> String {
    let s = &b.surface;
    let sa = &b.surface_alt;
    let ink = &b.ink;
    let muted = &b.ink_muted;
    let bdr = &b.border;
    let acc = &b.accent;
    let aink = &b.accent_ink;
    let dng = &b.danger;
    let dink = &b.danger_ink;
    let sxs = &b.space_xs;
    let ssm = &b.space_sm;
    let smd = &b.space_md;
    let slg = &b.space_lg;
    let rsm = &b.radius_sm;
    let rmd = &b.radius_md;
    let rpill = &b.radius_pill;
    let fsm = &b.font_sm;
    let fmd = &b.font_md;
    let flg = &b.font_lg;

    let body = match spec.id {
        "button" => format!(
            r#"public component KitButton{impl_clause} {{
  prop label: string = "Continue"
  variant tone = primary | secondary | ghost | danger

  render Button root {{
    style {{
      minHeight: 48px
      minWidth: 48px
      padding: t.{ssm} t.{smd}
      background: t.{acc}
      borderRadius: t.{rmd}
    }}
    style variant secondary {{ background: t.{sa} }}
    style variant ghost {{ background: transparent }}
    style variant danger {{ background: t.{dng} }}
    Text labelText {{
      style {{
        color: t.{aink}
        fontSize: t.{fmd}
        fontWeight: 600
      }}
      style variant secondary {{ color: t.{ink} }}
      style variant ghost {{ color: t.{ink} }}
      text label
    }}
  }}
}}
"#
        ),
        "badge" => format!(
            r#"public component KitBadge{impl_clause} {{
  prop label: string = "Beta"
  variant tone = neutral | accent | danger

  render Row root {{
    style {{
      padding: t.{sxs} t.{ssm}
      background: t.{sa}
      borderRadius: t.{rpill}
    }}
    style variant accent {{ background: t.{acc} }}
    style variant danger {{ background: t.{dng} }}
    Text labelText {{
      style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
      style variant accent {{ color: t.{aink} }}
      style variant danger {{ color: t.{dink} }}
      text label
    }}
  }}
}}
"#
        ),
        "card" => format!(
            r#"public component KitCard{impl_clause} {{
  prop title: string = "Overview"
  prop subtitle: string = "Reusable tokenized surface container."

  render Column root {{
    style {{
      padding: t.{smd}
      gap: t.{ssm}
      background: t.{s}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderColor: t.{bdr}
    }}
    Text heading {{
      style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
      text title
    }}
    Text lead {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      text subtitle
    }}
    slot children {{
      Text bodyCopy {{
        style {{ color: t.{ink}; fontSize: t.{fmd} }}
        text "Card content"
      }}
    }}
  }}
}}
"#
        ),
        "input" => format!(
            r#"public component KitInput{impl_clause} {{
  prop label: string = "Email"
  prop placeholder: string = "name@company.com"
  prop helper: string = "We never share your address."
  variant invalid

  render Column root {{
    style {{ gap: t.{sxs} }}
    Text caption {{
      style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
      text label
    }}
    TextField field(placeholder: placeholder) {{
      style {{
        minHeight: 48px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
        color: t.{ink}
        fontSize: t.{fmd}
      }}
      style variant invalid {{ borderColor: t.{dng} }}
    }}
    Text helperText {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      style variant invalid {{ color: t.{dng} }}
      text helper
    }}
  }}
}}
"#
        ),
        "select" => format!(
            r#"public component KitSelect{impl_clause} {{
  prop label: string = "Region"
  prop valueLabel: string = "US West"

  render Column root {{
    style {{ gap: t.{sxs} }}
    Text fieldLabel {{
      style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
      text label
    }}
    Button triggerBtn {{
      style {{
        minHeight: 48px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text selectedValue {{
        style {{ color: t.{ink}; fontSize: t.{fmd} }}
        text valueLabel
      }}
    }}
  }}
}}
"#
        ),
        "tabs" => format!(
            r#"public component KitTabs{impl_clause} {{
  prop firstLabel: string = "General"
  prop secondLabel: string = "Security"
  variant activeTab = first | second

  render Column root {{
    style {{ gap: t.{smd} }}
    Row tabList {{
      style {{
        gap: t.{sxs}
        padding: t.{sxs}
        background: t.{sa}
        borderRadius: t.{rmd}
      }}
      Button firstBtn {{
        style {{
          minHeight: 48px
          padding: t.{ssm} t.{smd}
          background: t.{s}
          borderRadius: t.{rsm}
        }}
        style variant second {{ background: transparent }}
        Text firstText {{
          style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
          style variant second {{ color: t.{muted} }}
          text firstLabel
        }}
      }}
      Button secondBtn {{
        style {{
          minHeight: 48px
          padding: t.{ssm} t.{smd}
          background: transparent
          borderRadius: t.{rsm}
        }}
        style variant second {{ background: t.{s} }}
        Text secondText {{
          style {{ color: t.{muted}; fontSize: t.{fsm}; fontWeight: 600 }}
          style variant second {{ color: t.{ink} }}
          text secondLabel
        }}
      }}
    }}
    Column panel {{
      style {{
        padding: t.{smd}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      slot children {{
        Text panelCopy {{
          style {{ color: t.{ink}; fontSize: t.{fmd} }}
          text "Tab panel content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "dialog" => format!(
            r#"public component KitDialog{impl_clause} {{
  prop title: string = "Confirm action"
  prop description: string = "Changes take effect immediately."
  prop confirmLabel: string = "Confirm"
  variant open

  render Column root {{
    style {{
      padding: t.{slg}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderColor: t.{bdr}
      opacity: 0
    }}
    style variant open {{ opacity: 1 }}
    Text heading {{
      style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
      text title
    }}
    Text desc {{
      style {{ color: t.{muted}; fontSize: t.{fsm} }}
      text description
    }}
    slot children {{
      Column bodySlot {{
        style {{ gap: t.{ssm} }}
      }}
    }}
    Button confirmBtn {{
      style {{
        minHeight: 48px
        padding: t.{ssm} t.{smd}
        background: t.{acc}
        borderRadius: t.{rsm}
      }}
      Text confirmText {{
        style {{ color: t.{aink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text confirmLabel
      }}
    }}
  }}
}}
"#
        ),
        "popover" => format!(
            r#"public component KitPopover{impl_clause} {{
  prop triggerLabel: string = "Details"
  prop heading: string = "Quick info"
  variant open

  render Column root {{
    style {{ gap: t.{sxs} }}
    Button triggerBtn {{
      style {{
        minHeight: 48px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text triggerText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text triggerLabel
      }}
    }}
    Column panel {{
      style {{
        padding: t.{smd}
        gap: t.{ssm}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
        opacity: 0
      }}
      style variant open {{ opacity: 1 }}
      Text titleText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text heading
      }}
      slot children {{
        Text bodyCopy {{
          style {{ color: t.{muted}; fontSize: t.{fsm} }}
          text "Popover content"
        }}
      }}
    }}
  }}
}}
"#
        ),
        "menu" => format!(
            r#"public component KitMenu{impl_clause} {{
  prop triggerLabel: string = "Actions"
  prop primaryAction: string = "Duplicate"
  prop dangerAction: string = "Delete"
  variant open

  render Column root {{
    style {{ gap: t.{sxs} }}
    Button triggerBtn {{
      style {{
        minHeight: 48px
        padding: t.{ssm} t.{smd}
        background: t.{s}
        borderRadius: t.{rsm}
        borderWidth: 1px
        borderColor: t.{bdr}
      }}
      Text triggerText {{
        style {{ color: t.{ink}; fontSize: t.{fsm}; fontWeight: 600 }}
        text triggerLabel
      }}
    }}
    Column menuList {{
      style {{
        padding: t.{sxs}
        gap: t.{sxs}
        background: t.{s}
        borderRadius: t.{rmd}
        borderWidth: 1px
        borderColor: t.{bdr}
        opacity: 0
      }}
      style variant open {{ opacity: 1 }}
      Button primaryItem {{
        style {{ minHeight: 48px; padding: t.{ssm} t.{smd} }}
        Text primaryText {{
          style {{ color: t.{ink}; fontSize: t.{fsm} }}
          text primaryAction
        }}
      }}
      Button dangerItem {{
        style {{ minHeight: 48px; padding: t.{ssm} t.{smd} }}
        Text dangerText {{
          style {{ color: t.{dng}; fontSize: t.{fsm} }}
          text dangerAction
        }}
      }}
    }}
  }}
}}
"#
        ),
        "toast" => format!(
            r#"public component KitToast{impl_clause} {{
  prop message: string = "Changes saved"
  prop dismissLabel: string = "Dismiss"
  variant tone = info | danger

  render Row root {{
    style {{
      padding: t.{ssm} t.{smd}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderColor: t.{bdr}
    }}
    style variant danger {{ borderColor: t.{dng} }}
    Text body {{
      style {{ color: t.{ink}; fontSize: t.{fsm} }}
      style variant danger {{ color: t.{dng} }}
      text message
    }}
    Button dismissBtn {{
      style {{
        minHeight: 48px
        padding: t.{sxs} t.{ssm}
        background: t.{sa}
        borderRadius: t.{rsm}
      }}
      Text dismissText {{
        style {{ color: t.{ink}; fontSize: t.{fsm} }}
        text dismissLabel
      }}
    }}
  }}
}}
"#
        ),
        _ => format!(
            r#"public component KitSheet{impl_clause} {{
  prop title: string = "Filters"
  prop closeLabel: string = "Done"
  variant open

  render Column root {{
    style {{
      padding: t.{slg}
      gap: t.{smd}
      background: t.{s}
      borderRadius: t.{rmd}
      borderWidth: 1px
      borderColor: t.{bdr}
      opacity: 0
    }}
    style variant open {{ opacity: 1 }}
    Row bar {{
      style {{ gap: t.{ssm} }}
      Text heading {{
        style {{ color: t.{ink}; fontSize: t.{flg}; fontWeight: 600 }}
        text title
      }}
      Spacer
      Button closeBtn {{
        style {{
          minHeight: 48px
          padding: t.{sxs} t.{ssm}
          background: t.{sa}
          borderRadius: t.{rsm}
        }}
        Text closeText {{
          style {{ color: t.{ink}; fontSize: t.{fsm} }}
          text closeLabel
        }}
      }}
    }}
    slot children {{
      Text sheetBody {{
        style {{ color: t.{muted}; fontSize: t.{fmd} }}
        text "Sheet content"
      }}
    }}
  }}
}}
"#
        ),
    };

    format!("target compose\n\nimport \"{tok_import}\" as t\n{contract_line}\n{body}")
}

fn render_html_controller(spec: &KitPrimitiveSpec) -> String {
    match spec.id {
        "dialog" | "sheet" => format!(
            r#"import React, {{ useEffect, useRef }} from "react";
import type {{ Base{name}Props }} from "./{id}.pc";

export type {name}ControllerProps = Base{name}Props & {{
  onOpenChange?: (open: boolean) => void;
  onConfirm?: () => void;
}};

export function {name}(Base: React.ComponentType<Base{name}Props>) {{
  return function Controlled{name}({{
    open = false,
    onOpenChange,
    onConfirm,
    ...rest
  }}: {name}ControllerProps) {{
    const dialogRef = useRef<HTMLDialogElement | null>(null);

    useEffect(() => {{
      const el = dialogRef.current;
      if (!el) return;
      if (open && !el.open) el.showModal();
      else if (!open && el.open) el.close();
    }}, [open]);

    return (
      <Base
        {{...rest}}
        ref={{dialogRef as React.Ref<never>}}
        open={{open}}
        onCancel={{(e) => {{
          e.preventDefault();
          onOpenChange?.(false);
        }}}}
        {action_prop}
      />
    );
  }};
}}
"#,
            name = spec.component_name,
            id = spec.id,
            action_prop = if spec.id == "dialog" {
                "confirmBtn={{ onClick: () => { onConfirm?.(); onOpenChange?.(false); }, ...rest.confirmBtn }}"
            } else {
                "closeBtn={{ onClick: () => onOpenChange?.(false), ...rest.closeBtn }}"
            }
        ),
        "tabs" => r#"import React, { useState } from "react";
import type { BaseKitTabsProps } from "./tabs.pc";

export type KitTabsControllerProps = BaseKitTabsProps & {
  onTabChange?: (tab: "first" | "second") => void;
};

export function KitTabs(Base: React.ComponentType<BaseKitTabsProps>) {
  return function ControlledKitTabs({
    activeTab,
    onTabChange,
    ...rest
  }: KitTabsControllerProps) {
    const [inner, setInner] = useState<"first" | "second">(activeTab ?? "first");
    const current = activeTab ?? inner;
    const select = (next: "first" | "second") => {
      setInner(next);
      onTabChange?.(next);
    };

    return (
      <Base
        {...rest}
        activeTab={current}
        firstBtn={{
          "aria-selected": current === "first",
          tabIndex: current === "first" ? 0 : -1,
          onClick: () => select("first"),
          onKeyDown: (e) => {
            if (e.key === "ArrowRight") select("second");
          },
          ...rest.firstBtn,
        }}
        secondBtn={{
          "aria-selected": current === "second",
          tabIndex: current === "second" ? 0 : -1,
          onClick: () => select("second"),
          onKeyDown: (e) => {
            if (e.key === "ArrowLeft") select("first");
          },
          ...rest.secondBtn,
        }}
      />
    );
  };
}
"#
        .to_string(),
        "popover" | "menu" => format!(
            r#"import React, {{ useEffect, useRef, useState }} from "react";
import type {{ Base{name}Props }} from "./{id}.pc";

export type {name}ControllerProps = Base{name}Props & {{
  onOpenChange?: (open: boolean) => void;
}};

export function {name}(Base: React.ComponentType<Base{name}Props>) {{
  return function Controlled{name}({{
    open,
    onOpenChange,
    ...rest
  }}: {name}ControllerProps) {{
    const [inner, setInner] = useState(Boolean(open));
    const isOpen = open ?? inner;
    const rootRef = useRef<HTMLDivElement | null>(null);

    const setOpen = (next: boolean) => {{
      setInner(next);
      onOpenChange?.(next);
    }};

    useEffect(() => {{
      if (!isOpen) return;
      const onKey = (e: KeyboardEvent) => {{
        if (e.key === "Escape") setOpen(false);
      }};
      const onPointerDown = (e: PointerEvent) => {{
        if (rootRef.current && !rootRef.current.contains(e.target as Node)) {{
          setOpen(false);
        }}
      }};
      window.addEventListener("keydown", onKey);
      window.addEventListener("pointerdown", onPointerDown);
      return () => {{
        window.removeEventListener("keydown", onKey);
        window.removeEventListener("pointerdown", onPointerDown);
      }};
    }}, [isOpen]);

    return (
      <Base
        {{...rest}}
        ref={{rootRef as React.Ref<never>}}
        open={{isOpen}}
        triggerBtn={{{{
          "aria-expanded": isOpen,
          onClick: () => setOpen(!isOpen),
          ...rest.triggerBtn,
        }}}}
      />
    );
  }};
}}
"#,
            name = spec.component_name,
            id = spec.id
        ),
        "toast" => r#"import React from "react";
import type { BaseKitToastProps } from "./toast.pc";

export type KitToastControllerProps = BaseKitToastProps & {
  onDismiss?: () => void;
};

export function KitToast(Base: React.ComponentType<BaseKitToastProps>) {
  return function ControlledKitToast({ onDismiss, ...rest }: KitToastControllerProps) {
    return (
      <Base
        {...rest}
        dismissBtn={{
          onClick: () => onDismiss?.(),
          ...rest.dismissBtn,
        }}
      />
    );
  };
}
"#
        .to_string(),
        _ => format!(
            r#"import React from "react";
import type {{ Base{name}Props }} from "./{id}.pc";

export function {name}(Base: React.ComponentType<Base{name}Props>) {{
  return function Controlled{name}(props: Base{name}Props) {{
    return <Base {{...props}} />;
  }};
}}
"#,
            name = spec.component_name,
            id = spec.id
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify::{verify_pc_workspace, VerifyRequest};
    use paperclip::{LintConfig, LintPreset};

    #[test]
    fn all_11_primitives_pass_strict_lint_across_html_swiftui_and_compose() {
        let all_ids: Vec<String> = kit_primitives().iter().map(|p| p.id.to_string()).collect();
        let plan = plan_kit_install(&KitInstallRequest {
            primitives: all_ids,
            targets: vec![KitTarget::Html, KitTarget::SwiftUi, KitTarget::Compose],
            out_dir: "pc/primitives".to_string(),
            existing_token_file: None,
        })
        .expect("plan install");

        let mut workspace = BTreeMap::new();
        workspace.insert(
            plan.token_file_path.clone(),
            plan.token_file_content.clone().expect("default tokens"),
        );
        for f in &plan.files {
            if f.path.ends_with(".pc") {
                workspace.insert(f.path.clone(), f.content.clone());
            }
        }

        let mut strict_cfg = LintConfig::default();
        strict_cfg.preset = LintPreset::Strict;

        for f in &plan.files {
            if !f.path.ends_with(".pc") || f.path.ends_with("contracts.pc") {
                continue;
            }
            let res = verify_pc_workspace(&VerifyRequest {
                path: f.path.clone(),
                source: f.content.clone(),
                files: workspace.clone(),
                extra_schema_jsons: BTreeMap::new(),
                lint_config: strict_cfg.clone(),
                auto_fix: false,
                variants: Vec::new(),
            });
            assert!(
                res.valid && res.error_count == 0 && res.warning_count == 0,
                "Primitive `{}` failed strict lint:\nerrors={} warnings={}\ndiagnostics={:#?}",
                f.path,
                res.error_count,
                res.warning_count,
                res.diagnostics
            );
        }
    }

    #[test]
    fn adapts_to_existing_repo_tokens_without_creating_rival_token_file() {
        let existing_tokens = "\
public token bgCanvas = #0b1020
public token bgCard = #141c31
public token bgCardAlt = #1c2742
public token borderSubtle = #263354
public token accentPrimary = #38bdf8
public token textPrimary = #f8fafc
public token textSecondary = #94a3b8
public token radiusCard = 18px
public token radiusPill = 999px
public token spaceMd = 16px
";
        let plan = plan_kit_install(&KitInstallRequest {
            primitives: vec!["button".to_string(), "card".to_string()],
            targets: vec![KitTarget::Html],
            out_dir: "pc/primitives".to_string(),
            existing_token_file: Some(("pc/tokens.pc".to_string(), existing_tokens.to_string())),
        })
        .expect("plan install");

        assert!(!plan.created_token_file);
        assert_eq!(plan.token_file_path, "pc/tokens.pc");
        assert_eq!(plan.token_binding.surface, "bgCard");
        assert_eq!(plan.token_binding.ink, "textPrimary");
        assert_eq!(plan.token_binding.accent, "accentPrimary");
        assert_eq!(plan.token_binding.border, "borderSubtle");
        // Single-target install should NOT create contracts.pc ceremony.
        assert!(!plan.files.iter().any(|f| f.path.ends_with("contracts.pc")));

        // Verify the patched single token file + installed primitives compile cleanly!
        let mut workspace = BTreeMap::new();
        workspace.insert(
            "pc/tokens.pc".to_string(),
            plan.token_file_content
                .clone()
                .unwrap_or_else(|| existing_tokens.to_string()),
        );
        for f in &plan.files {
            if f.path.ends_with(".pc") {
                workspace.insert(f.path.clone(), f.content.clone());
            }
        }
        let btn = plan.files.iter().find(|f| f.path.ends_with("button.pc")).unwrap();
        let res = verify_pc_workspace(&VerifyRequest {
            path: btn.path.clone(),
            source: btn.content.clone(),
            files: workspace,
            extra_schema_jsons: BTreeMap::new(),
            lint_config: LintConfig::default(),
            auto_fix: false,
            variants: Vec::new(),
        });
        assert!(res.valid, "button against existing repo tokens failed: {:?}", res.diagnostics);
    }
}
