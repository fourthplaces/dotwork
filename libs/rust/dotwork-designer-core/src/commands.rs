use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// 1. Portable Command Eligibility, Shortcut Formatting, Keymap & Hold Tracking
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandWhen {
    #[serde(rename = "global")]
    Global,
    #[serde(rename = "workspace")]
    Workspace,
    #[serde(rename = "canvas")]
    Canvas,
    #[serde(rename = "selection.entity")]
    SelectionEntity,
    #[serde(rename = "panel.chat")]
    PanelChat,
    #[serde(rename = "panel.design")]
    PanelDesign,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandEnv {
    #[serde(default)]
    pub in_workspace: bool,
    #[serde(default)]
    pub in_preview: bool,
    #[serde(default)]
    pub modal_doodle: bool,
    #[serde(default)]
    pub modal_new_project: bool,
    #[serde(default)]
    pub has_selected_entity: bool,
    #[serde(default)]
    pub right_panel_open: bool,
    #[serde(default)]
    pub right_panel_tab: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandBindingDescriptor {
    pub id: String,
    pub shortcut: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub when: CommandWhen,
    #[serde(default)]
    pub hold: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyEventInput {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub meta_key: bool,
    #[serde(default)]
    pub ctrl_key: bool,
    #[serde(default)]
    pub alt_key: bool,
    #[serde(default)]
    pub shift_key: bool,
    #[serde(default)]
    pub repeat: bool,
    #[serde(default)]
    pub is_typing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedBinding {
    pub modifier_mod: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

pub fn is_when_active(when: CommandWhen, env: &CommandEnv) -> bool {
    match when {
        CommandWhen::Global => true,
        CommandWhen::Workspace => env.in_workspace,
        CommandWhen::Canvas => {
            env.in_workspace && !env.in_preview && !env.modal_doodle && !env.modal_new_project
        }
        CommandWhen::SelectionEntity => {
            env.in_workspace
                && !env.in_preview
                && env.has_selected_entity
                && !env.modal_doodle
                && !env.modal_new_project
        }
        CommandWhen::PanelChat => {
            env.in_workspace
                && !env.in_preview
                && env.right_panel_open
                && env.right_panel_tab == "chat"
        }
        CommandWhen::PanelDesign => {
            env.in_workspace
                && !env.in_preview
                && env.right_panel_open
                && env.right_panel_tab == "design"
        }
    }
}

pub fn when_specificity(when: CommandWhen) -> u8 {
    match when {
        CommandWhen::SelectionEntity => 4,
        CommandWhen::PanelChat | CommandWhen::PanelDesign => 3,
        CommandWhen::Canvas => 2,
        CommandWhen::Workspace => 1,
        CommandWhen::Global => 0,
    }
}

pub fn parse_binding(spec: &str) -> ParsedBinding {
    let mut modifier_mod = false;
    let mut shift = false;
    let mut alt = false;

    if spec.ends_with("++") || spec == "+" {
        let prefix = &spec[..spec.len().saturating_sub(1)];
        for part in prefix.split('+') {
            match part.trim().to_ascii_lowercase().as_str() {
                "mod" | "cmd" | "meta" | "ctrl" => modifier_mod = true,
                "shift" => shift = true,
                "alt" | "option" => alt = true,
                _ => {}
            }
        }
        return ParsedBinding {
            modifier_mod,
            shift,
            alt,
            key: "+".to_string(),
        };
    }

    let raw_parts: Vec<&str> = spec.split('+').collect();
    let len = raw_parts.len();
    let tokens: Vec<&str> = raw_parts
        .into_iter()
        .enumerate()
        .filter(|(idx, t)| !(*t == "" && *idx == len.saturating_sub(1)))
        .map(|(_, t)| t)
        .collect();

    let mut key = String::new();
    for (i, raw) in tokens.iter().enumerate() {
        let lower = raw.trim().to_ascii_lowercase();
        if i + 1 < tokens.len() {
            match lower.as_str() {
                "mod" | "cmd" | "meta" | "ctrl" => {
                    modifier_mod = true;
                    continue;
                }
                "shift" => {
                    shift = true;
                    continue;
                }
                "alt" | "option" => {
                    alt = true;
                    continue;
                }
                _ => {}
            }
        }
        key = lower;
    }

    ParsedBinding {
        modifier_mod,
        shift,
        alt,
        key,
    }
}

pub fn normalize_event_key(e: &KeyEventInput) -> String {
    if e.key == " " {
        return "space".to_string();
    }
    if e.key == "Equal" || e.code == "Equal" {
        return if e.shift_key { "+" } else { "=" }.to_string();
    }
    match e.code.as_str() {
        "Minus" => return "-".to_string(),
        "Digit0" => return "0".to_string(),
        "Slash" => return if e.shift_key { "?" } else { "/" }.to_string(),
        "BracketLeft" => return "[".to_string(),
        "BracketRight" => return "]".to_string(),
        "Backslash" => return "\\".to_string(),
        _ => {}
    }
    if e.code.starts_with("Key") && e.code.len() == 4 {
        return e.code[3..].to_ascii_lowercase();
    }
    e.key.to_ascii_lowercase()
}

pub fn binding_matches_event(binding: &ParsedBinding, e: &KeyEventInput) -> bool {
    let modifier_mod = e.meta_key || e.ctrl_key;
    if binding.modifier_mod != modifier_mod {
        return false;
    }
    if binding.alt != e.alt_key {
        return false;
    }
    let ev_key = normalize_event_key(e);
    let implicit_shift = binding.key == "?" || binding.key == "+";
    if !implicit_shift && binding.shift != e.shift_key {
        return false;
    }
    if implicit_shift && binding.shift && !e.shift_key {
        return false;
    }
    ev_key == binding.key || e.key.to_ascii_lowercase() == binding.key
}

pub fn format_shortcut_label(shortcut: &str, is_mac: bool, hold: bool) -> String {
    let parsed = parse_binding(shortcut);
    let mut parts: Vec<String> = Vec::new();
    if parsed.modifier_mod {
        parts.push(if is_mac { "⌘" } else { "Ctrl" }.to_string());
    }
    if parsed.alt {
        parts.push(if is_mac { "⌥" } else { "Alt" }.to_string());
    }
    if parsed.shift {
        parts.push(if is_mac { "⇧" } else { "Shift" }.to_string());
    }
    let key_label = match parsed.key.as_str() {
        "=" | "+" => "+".to_string(),
        "-" => "−".to_string(),
        "space" => "Space".to_string(),
        "backspace" => if is_mac { "⌫" } else { "Bksp" }.to_string(),
        "delete" => "Del".to_string(),
        "escape" => "Esc".to_string(),
        "\\" => "\\".to_string(),
        "[" => "[".to_string(),
        "]" => "]".to_string(),
        "/" => "/".to_string(),
        "?" => "?".to_string(),
        other => other.to_ascii_uppercase(),
    };
    parts.push(key_label);
    let joined = if is_mac {
        parts.join("")
    } else {
        parts.join("+")
    };
    if hold {
        format!("Hold {joined}")
    } else {
        joined
    }
}

/// Resolves the highest-specificity eligible command matching `key_event` in `env`.
pub fn match_command_key<'a>(
    commands: &'a [CommandBindingDescriptor],
    env: &CommandEnv,
    key_event: &KeyEventInput,
) -> Option<&'a CommandBindingDescriptor> {
    let mut best: Option<(&CommandBindingDescriptor, u8)> = None;
    for cmd in commands {
        if !is_when_active(cmd.when, env) {
            continue;
        }
        let mut matched = false;
        for spec in std::iter::once(cmd.shortcut.as_str())
            .chain(cmd.aliases.iter().map(String::as_str))
        {
            let b = parse_binding(spec);
            if key_event.is_typing {
                let allow_while_typing = b.key == "escape"
                    || (b.modifier_mod
                        && matches!(
                            b.key.as_str(),
                            "=" | "+" | "-" | "0" | "2" | "k" | "[" | "]" | "\\" | "/"
                        ));
                if !allow_while_typing {
                    continue;
                }
            }
            if binding_matches_event(&b, key_event) {
                matched = true;
                break;
            }
        }
        if matched {
            let spec = when_specificity(cmd.when);
            if best.map(|(_, s)| spec > s).unwrap_or(true) {
                best = Some((cmd, spec));
            }
        }
    }
    best.map(|(cmd, _)| cmd)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum KeymapTransitionEvent {
    KeyDown {
        event: KeyEventInput,
    },
    KeyUp {
        event: KeyEventInput,
    },
    WindowBlur,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeymapDecision {
    Noop,
    Execute {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    HoldBegin {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    HoldRepeatConsumed {
        #[serde(rename = "commandId")]
        command_id: String,
    },
    HoldRelease {
        #[serde(rename = "commandIds")]
        command_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeymapTransitionResult {
    pub active_holds: Vec<String>,
    pub decision: KeymapDecision,
}

/// Pure spring-loaded hold + command dispatch state machine shared across Web and Swift/macOS.
pub fn transition_keymap(
    active_holds: &[String],
    commands: &[CommandBindingDescriptor],
    env: &CommandEnv,
    ev: KeymapTransitionEvent,
) -> KeymapTransitionResult {
    let mut holds = active_holds.to_vec();
    match ev {
        KeymapTransitionEvent::KeyDown { event } => {
            let Some(cmd) = match_command_key(commands, env, &event) else {
                return KeymapTransitionResult {
                    active_holds: holds,
                    decision: KeymapDecision::Noop,
                };
            };
            if cmd.hold {
                if event.repeat || holds.iter().any(|id| id == &cmd.id) {
                    return KeymapTransitionResult {
                        active_holds: holds,
                        decision: KeymapDecision::HoldRepeatConsumed {
                            command_id: cmd.id.clone(),
                        },
                    };
                }
                holds.push(cmd.id.clone());
                return KeymapTransitionResult {
                    active_holds: holds,
                    decision: KeymapDecision::HoldBegin {
                        command_id: cmd.id.clone(),
                    },
                };
            }
            KeymapTransitionResult {
                active_holds: holds,
                decision: KeymapDecision::Execute {
                    command_id: cmd.id.clone(),
                },
            }
        }
        KeymapTransitionEvent::KeyUp { event } => {
            if holds.is_empty() {
                return KeymapTransitionResult {
                    active_holds: holds,
                    decision: KeymapDecision::Noop,
                };
            }
            let ev_key = normalize_event_key(&event);
            let raw_lower = event.key.to_ascii_lowercase();
            let mut released = Vec::new();
            let mut remaining = Vec::new();
            for id in holds {
                let matches_key = commands
                    .iter()
                    .find(|c| c.id == id)
                    .map(|cmd| {
                        std::iter::once(cmd.shortcut.as_str())
                            .chain(cmd.aliases.iter().map(String::as_str))
                            .map(parse_binding)
                            .any(|b| b.key == ev_key || b.key == raw_lower)
                    })
                    .unwrap_or(false);
                if matches_key {
                    released.push(id);
                } else {
                    remaining.push(id);
                }
            }
            let decision = if released.is_empty() {
                KeymapDecision::Noop
            } else {
                KeymapDecision::HoldRelease {
                    command_ids: released,
                }
            };
            KeymapTransitionResult {
                active_holds: remaining,
                decision,
            }
        }
        KeymapTransitionEvent::WindowBlur => {
            if holds.is_empty() {
                return KeymapTransitionResult {
                    active_holds: holds,
                    decision: KeymapDecision::Noop,
                };
            }
            KeymapTransitionResult {
                active_holds: Vec::new(),
                decision: KeymapDecision::HoldRelease { command_ids: holds },
            }
        }
    }
}

// ============================================================================
// 2. Spotlight QuickFind Semantic Concept-Bucket Search & Ranking
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchBucketId {
    A11y,
    Properties,
    Colors,
    Craft,
    Layout,
    Typography,
    Motion,
    Icons,
    Workspace,
}

impl SearchBucketId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A11y => "a11y",
            Self::Properties => "properties",
            Self::Colors => "colors",
            Self::Craft => "craft",
            Self::Layout => "layout",
            Self::Typography => "typography",
            Self::Motion => "motion",
            Self::Icons => "icons",
            Self::Workspace => "workspace",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::A11y => "Accessibility",
            Self::Properties => "Properties & Style",
            Self::Colors => "Colors & Theme",
            Self::Craft => "Craft, Taste & Rules",
            Self::Layout => "Layout & Spacing",
            Self::Typography => "Typography",
            Self::Motion => "Motion & Animation",
            Self::Icons => "Icons & Vector",
            Self::Workspace => "Workspace & Panels",
        }
    }

    pub fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::A11y => &[
                "a11y", "accessibility", "accessible", "wcag", "apca", "contrast", "readable",
                "readability", "legible", "legibility", "focus", "keyboard", "aria",
                "screenreader", "tap", "touch", "target", "scrim", "colorblind", "vision",
                "protanopia", "deuteranopia", "reduced-motion",
            ],
            Self::Properties => &[
                "properties", "property", "props", "prop", "inspector", "styles", "style", "css",
                "attributes", "design", "variables", "vars", "tokens", "token",
            ],
            Self::Colors => &[
                "color", "colors", "colour", "colours", "palette", "theme", "themes", "fill",
                "background", "bg", "ink", "surface", "accent", "swatch", "dark", "light",
                "daylight", "hex", "oklch", "rgba",
            ],
            Self::Craft => &[
                "craft", "taste", "lint", "linter", "rules", "rule", "standards", "standard",
                "guardrails", "guardrail", "quality", "optical", "concentric", "slop", "restraint",
                "polish", "toml", "settings", "preferences", "config", "ai",
            ],
            Self::Layout => &[
                "layout", "spacing", "space", "gap", "padding", "margin", "radius", "radii",
                "border", "size", "width", "height", "grid", "flex", "responsive", "mobile",
                "320px", "rtl", "i18n", "overflow", "clip",
            ],
            Self::Typography => &[
                "typography", "type", "font", "fonts", "text", "heading", "measure", "leading",
                "line-height", "mono", "sans", "caption", "body", "title",
            ],
            Self::Motion => &[
                "motion", "animate", "animation", "spring", "transition", "easing", "duration",
                "keyframes", "blend", "timeline",
            ],
            Self::Icons => &["icon", "icons", "svg", "glyph", "symbol", "vector", "emoji", "lucide"],
            Self::Workspace => &[
                "workspace", "panel", "panels", "sidebar", "layers", "files", "chat", "canvas",
                "stage", "view", "hotkeys", "shortcuts", "keys", "command", "commands", "settings",
                "preferences",
            ],
        }
    }

    pub const ALL: [SearchBucketId; 9] = [
        Self::A11y,
        Self::Properties,
        Self::Colors,
        Self::Craft,
        Self::Layout,
        Self::Typography,
        Self::Motion,
        Self::Icons,
        Self::Workspace,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickFindItemKind {
    Component,
    File,
    Folder,
    Token,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickFindItem {
    pub id: String,
    pub kind: QuickFindItemKind,
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub buckets: Vec<SearchBucketId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickFindScoredHit {
    pub id: String,
    pub score: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_bucket_label: Option<String>,
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn is_color_literal(v: &str) -> bool {
    v.starts_with('#')
        || v.starts_with("rgb(")
        || v.starts_with("rgba(")
        || v.starts_with("hsl(")
        || v.starts_with("hsla(")
        || v.starts_with("oklch(")
}

fn is_numeric_length_literal(v: &str) -> bool {
    for suffix in ["px", "rem", "em", "%"] {
        if let Some(num) = v.strip_suffix(suffix) {
            if !num.is_empty() && num.parse::<f64>().is_ok() {
                return true;
            }
        }
    }
    false
}

fn is_duration_literal(v: &str) -> bool {
    for suffix in ["ms", "s"] {
        if let Some(num) = v.strip_suffix(suffix) {
            if !num.is_empty() && !num.starts_with('-') && num.parse::<f64>().is_ok() {
                return true;
            }
        }
    }
    false
}

pub fn infer_item_buckets(item: &QuickFindItem) -> Vec<SearchBucketId> {
    let mut out: BTreeSet<SearchBucketId> = item.buckets.iter().copied().collect();
    let name_l = item.name.to_lowercase();
    let path_l = item.path.to_lowercase();
    let val_l = item
        .token_value
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase();

    match item.kind {
        QuickFindItemKind::Token => {
            out.insert(SearchBucketId::Properties);
            if is_color_literal(&val_l)
                || contains_any(
                    &name_l,
                    &[
                        "color", "bg", "ink", "surface", "accent", "border", "shadow", "danger",
                        "warn", "live", "prop", "tint", "wash", "glass",
                    ],
                )
            {
                out.insert(SearchBucketId::Colors);
            }
            if contains_any(
                &name_l,
                &[
                    "space", "gap", "pad", "radius", "control", "width", "height", "inset", "size",
                ],
            ) || is_numeric_length_literal(&val_l)
            {
                out.insert(SearchBucketId::Layout);
            }
            if contains_any(
                &name_l,
                &["font", "text", "line", "letter", "heading", "caption", "mono", "sans"],
            ) {
                out.insert(SearchBucketId::Typography);
            }
            if contains_any(&name_l, &["motion", "spring", "ease", "duration", "delay"])
                || is_duration_literal(&val_l)
            {
                out.insert(SearchBucketId::Motion);
            }
            if name_l.contains("icon") {
                out.insert(SearchBucketId::Icons);
            }
        }
        QuickFindItemKind::Component => {
            if name_l.starts_with("icon") || path_l.contains("icon") {
                out.insert(SearchBucketId::Icons);
            } else if contains_any(
                &name_l,
                &[
                    "button", "input", "switch", "checkbox", "radio", "slider", "modal", "dialog",
                    "tab", "menu",
                ],
            ) {
                out.insert(SearchBucketId::A11y);
            }
            if contains_any(
                &name_l,
                &["color", "picker", "swatch", "field", "inspector", "prop"],
            ) {
                out.insert(SearchBucketId::Properties);
            }
        }
        QuickFindItemKind::File => {
            if contains_any(&name_l, &["token", "theme", "palette", "color"])
                || contains_any(&path_l, &["token", "theme"])
            {
                out.insert(SearchBucketId::Colors);
                out.insert(SearchBucketId::Properties);
            }
            if name_l.contains("icon") {
                out.insert(SearchBucketId::Icons);
            }
            if name_l == "dotwork.toml" || name_l.ends_with(".toml") {
                out.insert(SearchBucketId::Craft);
                out.insert(SearchBucketId::Workspace);
            }
        }
        QuickFindItemKind::Folder | QuickFindItemKind::Command => {}
    }

    if !item.keywords.is_empty() {
        let kw_set: BTreeSet<String> = item.keywords.iter().map(|k| k.to_lowercase()).collect();
        for bucket in SearchBucketId::ALL {
            if kw_set.contains(bucket.as_str())
                || bucket.aliases().iter().any(|a| kw_set.contains(*a))
            {
                out.insert(bucket);
            }
        }
    }

    out.into_iter().collect()
}

fn matching_buckets_for_term(term: &str) -> BTreeMap<SearchBucketId, u32> {
    let mut matched = BTreeMap::new();
    for bucket in SearchBucketId::ALL {
        if bucket.as_str() == term {
            matched.insert(bucket, 74);
            continue;
        }
        let mut best = 0u32;
        for alias in bucket.aliases() {
            if *alias == term {
                best = best.max(72);
                break;
            }
            if term.chars().count() >= 3 && alias.starts_with(term) {
                best = best.max(52);
            }
        }
        if best > 0 {
            matched.insert(bucket, best);
        }
    }
    matched
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut n_chars = needle.chars();
    let Some(mut target) = n_chars.next() else {
        return true;
    };
    for c in haystack.chars() {
        if c == target {
            match n_chars.next() {
                Some(next) => target = next,
                None => return true,
            }
        }
    }
    false
}

/// Multi-word AND, concept-bucket-aware Spotlight QuickFind search returning ranked item IDs.
pub fn search_quick_find(items: &[QuickFindItem], raw_query: &str) -> Vec<QuickFindScoredHit> {
    let lower_query = raw_query.trim().to_lowercase();
    let terms: Vec<&str> = lower_query.split_whitespace().collect();
    if terms.is_empty() {
        return items
            .iter()
            .map(|item| QuickFindScoredHit {
                id: item.id.clone(),
                score: 1,
                matched_bucket_label: None,
            })
            .collect();
    }

    let term_buckets: Vec<BTreeMap<SearchBucketId, u32>> =
        terms.iter().map(|t| matching_buckets_for_term(t)).collect();

    let mut scored: Vec<(QuickFindScoredHit, String)> = Vec::new();

    for item in items {
        let name_l = item.name.to_lowercase();
        let path_l = item.path.to_lowercase();
        let subtitle_l = item.subtitle.as_deref().unwrap_or("").to_lowercase();
        let value_l = item.token_value.as_deref().unwrap_or("").to_lowercase();
        let desc_l = item.description.as_deref().unwrap_or("").to_lowercase();
        let keywords_l: Vec<String> = item.keywords.iter().map(|k| k.to_lowercase()).collect();
        let buckets: BTreeSet<SearchBucketId> = infer_item_buckets(item).into_iter().collect();

        let mut total_score = 0u32;
        let mut matched_all = true;
        let mut bucket_label: Option<String> = None;
        let mut used_buckets: BTreeSet<SearchBucketId> = BTreeSet::new();

        for (idx, term) in terms.iter().enumerate() {
            let term_len = term.chars().count();
            let mut score = 0u32;

            // 1. Direct name match (always outranks broad bucket hits).
            if name_l == *term {
                score = score.max(120);
            } else if name_l.starts_with(term) {
                score = score.max(92);
            } else if name_l.contains(term) {
                score = score.max(68);
            }

            // 2. Explicit keywords.
            for kw in &keywords_l {
                if kw == term {
                    score = score.max(64);
                    break;
                }
                if term_len >= 2 && kw.starts_with(term) {
                    score = score.max(54);
                } else if term_len >= 3 && kw.contains(term) {
                    score = score.max(44);
                }
            }

            // 3. Path, subtitle, description & token value.
            if path_l.contains(term) {
                score = score.max(42);
            }
            if !subtitle_l.is_empty() && subtitle_l.contains(term) {
                score = score.max(36);
            }
            if !desc_l.is_empty() && desc_l.contains(term) {
                score = score.max(32);
            }
            if !value_l.is_empty() && value_l.contains(term) {
                score = score.max(26);
            }

            // 4. Semantic bucket expansion (never reusing an already-consumed bucket).
            let mut matched_bucket: Option<SearchBucketId> = None;
            let mut best_bucket_score = 0u32;
            for (b_id, b_score) in &term_buckets[idx] {
                if buckets.contains(b_id)
                    && !used_buckets.contains(b_id)
                    && *b_score > best_bucket_score
                {
                    best_bucket_score = *b_score;
                    matched_bucket = Some(*b_id);
                }
            }
            if best_bucket_score > score {
                score = best_bucket_score;
            }

            // 5. Fuzzy subsequence fallback on item name.
            if score == 0 && term_len >= 2 && is_subsequence(term, &name_l) {
                score = 16;
            }

            if score == 0 {
                matched_all = false;
                break;
            }

            total_score += score;
            if let Some(b) = matched_bucket {
                used_buckets.insert(b);
                if bucket_label.is_none() {
                    bucket_label = Some(b.label().to_string());
                }
            }
        }

        if matched_all {
            scored.push((
                QuickFindScoredHit {
                    id: item.id.clone(),
                    score: total_score,
                    matched_bucket_label: bucket_label,
                },
                name_l,
            ));
        }
    }

    scored.sort_by(|a, b| b.0.score.cmp(&a.0.score).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(hit, _)| hit).collect()
}
