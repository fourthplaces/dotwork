//! Target-agnostic Paperclip (`.pc`) AST with deterministic `source_id`s, byte/line-col spans,
//! and structured `docco` comments cleanly separated from runtime semantics.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefPath {
    pub segments: Vec<String>,
}

impl RefPath {
    pub fn single(name: impl Into<String>) -> Self {
        Self { segments: vec![name.into()] }
    }

    pub fn display(&self) -> String {
        self.segments.join(".")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallArg {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Expr {
    Number(f64),
    Measurement { value: f64, unit: String },
    HexColor(String),
    Bool(bool),
    Str(String),
    Keyword(String),
    Reference(RefPath),
    Var(RefPath),
    FunctionCall { name: String, args: Vec<CallArg> },
    List(Vec<Expr>),
    Map(Vec<(String, Expr)>),
    Spaced(Vec<Expr>),
    Comma(Vec<Expr>),
    /// Preserved raw CSS expression (e.g. Grid `[sidebar] 240px [main] 1fr` or `calc(...)`).
    Raw(String),
    /// Numeric range literal (`25..80`, `-90..90`).
    Range { min: Box<Expr>, max: Box<Expr> },
}

impl Expr {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Expr::Number(n) => Some(*n),
            Expr::Measurement { value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn unit(&self) -> Option<&str> {
        match self {
            Expr::Measurement { unit, .. } => Some(unit.as_str()),
            _ => None,
        }
    }

    pub fn as_str_like(&self) -> Option<&str> {
        match self {
            Expr::Str(s) | Expr::Keyword(s) | Expr::HexColor(s) | Expr::Raw(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocAnnotation {
    pub name: String,
    pub args: Vec<CallArg>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocComment {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<DocAnnotation>,
}

impl DocComment {
    pub fn annotation(&self, name: &str) -> Option<&DocAnnotation> {
        self.annotations.iter().find(|a| a.name == name)
    }

    pub fn string_annotation(&self, name: &str) -> Option<String> {
        self.annotation(name)
            .and_then(|a| a.args.first())
            .and_then(|arg| arg.value.as_str_like())
            .map(str::to_string)
    }

    pub fn bool_annotation(&self, name: &str) -> Option<bool> {
        self.annotation(name).map(|a| {
            a.args
                .first()
                .map(|arg| match arg.value {
                    Expr::Bool(b) => b,
                    _ => true,
                })
                .unwrap_or(true)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decl {
    pub id: String,
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDecl {
    pub id: String,
    pub path: String,
    pub namespace: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    pub value: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
}

/// Document-level variant flag for global theming, density, or responsive token/style modes
/// (`public variant light`, `public variant mobile trigger { "@media (max-width: 640px)" }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocVariantDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<Vec<TriggerAtom>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
}

/// Single token override entry inside a `token variant <combo> { target: value }` block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenVariantOverride {
    pub id: String,
    pub target: RefPath,
    pub value: Expr,
    pub span: Span,
}

/// Global token override block mirroring `style variant <combo> { ... }` verbatim:
/// `token variant light { bg: #f8f9fb; surface: #ffffff }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenVariantBlock {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variant_combos: Vec<Vec<RefPath>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<TokenVariantOverride>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropDecl {
    pub id: String,
    pub name: String,
    /// Optional explicit type annotation (`number`, `color`, `seed`, `string`, `bool`, etc.).
    /// When `None`, the type is inferred deterministically from `default` / `constraints`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_type: Option<String>,
    /// Optional default expression (may be omitted for required props with an explicit `: type`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Expr>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Decl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
}

impl PropDecl {
    pub fn constraint(&self, name: &str) -> Option<&Expr> {
        self.constraints
            .iter()
            .find(|c| c.name == name)
            .map(|c| &c.value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropNamespaceDecl {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<PropDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptDecl {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<(String, Expr)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleBlock {
    pub id: String,
    pub is_public: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// DNF variant activation combos: outer Vec = OR (comma-separated), inner Vec = AND (`+`).
    /// Example: `style variant a + b, c + d, e` -> `[["a","b"], ["c","d"], ["e"]]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variant_combos: Vec<Vec<String>>,
    /// Optional self-targeting pseudo-element or pseudo-class suffix on the styled element
    /// (e.g. `"::placeholder"`, `"::before"`, `":focus-visible"`). Zero combinators / zero cascade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pseudo: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<RefPath>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declarations: Vec<Decl>,
    pub span: Span,
}

impl StyleBlock {
    pub fn is_base(&self) -> bool {
        self.variant_combos.is_empty() && self.pseudo.is_none()
    }
}

/// Strictly validate an element-local `style "<pseudo>"` suffix: only self-targeting
/// pseudo-elements (`::...`) and pseudo-classes (`:...`) are allowed — never combinators,
/// tag names, classes, or cascade selectors.
pub fn validate_style_pseudo(pseudo: &str) -> Result<(), (String, Option<String>)> {
    let trimmed = pseudo.trim();
    if trimmed.is_empty() {
        return Err((
            "Empty pseudo selector in `style` block.".to_string(),
            Some("Use a self-targeting pseudo-element or pseudo-class such as `\"::placeholder\"` or `\":focus-visible\"`.".to_string()),
        ));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || matches!(c, '>' | '+' | '~' | ',' | '.' | '#' | '*' | '[' | ']' | '&')) {
        return Err((
            format!("Invalid pseudo selector `\"{trimmed}\"`: combinators and cascade selectors are forbidden in Paperclip."),
            Some("Only self-targeting pseudo-elements (`::placeholder`, `::before`, `::after`) and pseudo-classes (`:hover`, `:focus-visible`) are allowed.".to_string()),
        ));
    }
    if let Some(hint) = match trimmed {
        ":placeholder" => Some("::placeholder"),
        ":before" => Some("::before"),
        ":after" => Some("::after"),
        ":selection" => Some("::selection"),
        ":first-line" => Some("::first-line"),
        ":first-letter" => Some("::first-letter"),
        ":marker" => Some("::marker"),
        _ => None,
    } {
        return Err((
            format!("Use double-colon pseudo-element syntax `\"{hint}\"` instead of `\"{trimmed}\"`."),
            Some(format!("Change `style \"{trimmed}\"` to `style \"{hint}\"`.")),
        ));
    }
    let valid_pseudo_element = matches!(
        trimmed,
        "::placeholder"
            | "::before"
            | "::after"
            | "::selection"
            | "::marker"
            | "::first-line"
            | "::first-letter"
            | "::backdrop"
            | "::file-selector-button"
    ) || ((trimmed.starts_with("::-webkit-") || trimmed.starts_with("::-moz-"))
        && trimmed[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-'));

    let valid_pseudo_class = matches!(
        trimmed,
        ":hover"
            | ":focus"
            | ":focus-visible"
            | ":focus-within"
            | ":active"
            | ":disabled"
            | ":enabled"
            | ":checked"
            | ":indeterminate"
            | ":placeholder-shown"
            | ":read-only"
            | ":invalid"
            | ":valid"
            | ":empty"
            | ":first-child"
            | ":last-child"
            | ":only-child"
            | ":visited"
            | ":link"
    );

    if valid_pseudo_element || valid_pseudo_class {
        Ok(())
    } else {
        Err((
            format!("Unsupported pseudo selector `\"{trimmed}\"` in `style` block."),
            Some("Supported pseudo-elements include `::placeholder`, `::before`, `::after`, `::selection`, `::-webkit-scrollbar*`; supported pseudo-classes include `:hover`, `:focus`, `:focus-visible`, `:active`, `:disabled`, `:checked`.".to_string()),
        ))
    }
}

/// First-class target-agnostic font declaration (`public font Manrope { src: asset("./fonts/Manrope.woff2"), weight: "200 800" }`
/// or `public font Inter { url: "https://fonts.googleapis.com/css2?family=Inter:wght@400..700&display=swap" }`).
/// Valid in untargeted `TokenFile`s (`target any`) and targeted `.pc` files alike.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Decl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
}

impl FontDecl {
    pub fn prop(&self, name: &str) -> Option<&Expr> {
        self.props
            .iter()
            .find(|p| p.name == name)
            .map(|p| &p.value)
    }

    pub fn family_name(&self) -> String {
        self.prop("family")
            .and_then(Expr::as_str_like)
            .map(str::to_string)
            .unwrap_or_else(|| self.name.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum TriggerAtom {
    Str(String),
    Reference(RefPath),
    Bool(bool),
    Call {
        name: String,
        args: Vec<CallArg>,
    },
    Compare {
        left: RefPath,
        op: String,
        right: Expr,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    pub combos: Vec<Vec<TriggerAtom>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VariantKind {
    Boolean {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        triggers: Vec<Vec<TriggerAtom>>,
    },
    Exclusive {
        group: String,
        states: Vec<String>,
        initial: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        triggers: Vec<Vec<TriggerAtom>>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantDecl {
    pub id: String,
    pub kind: VariantKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionDecl {
    pub id: String,
    pub from: String,
    pub to: String,
    pub bidirectional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Decl>,
    pub span: Span,
}

/// First-class named reusable transition preset (`public transition wind { duration: 4.5, ... }`)
/// declared at document or namespace scope and referenced by typed symbol path (`change: motion.wind`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedTransitionDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Decl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlendStopDecl {
    pub at: Expr,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlendDecl {
    pub id: String,
    pub driver: String,
    pub stops: Vec<BlendStopDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverrideNode {
    pub id: String,
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<StyleBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attrs: Vec<(String, Expr)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementNode {
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<(String, Expr)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<StyleBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<OverrideNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ChildNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    #[serde(default)]
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChildNode {
    Element(ElementNode),
    Text {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        value: Expr,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        styles: Vec<StyleBlock>,
        span: Span,
    },
    Slot {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ChildNode>,
        span: Span,
    },
    Insert {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ChildNode>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<PropDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<PropNamespaceDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<VariantDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<TransitionDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blends: Vec<BlendDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<ElementNode>,
    pub span: Span,
}

impl ComponentDecl {
    /// Iterate every prop on this component as `(optional_namespace, &PropDecl)` in declaration order.
    pub fn all_props(&self) -> Vec<(Option<&str>, &PropDecl)> {
        let mut out: Vec<(Option<&str>, &PropDecl)> =
            self.props.iter().map(|p| (None, p)).collect();
        for ns in &self.namespaces {
            for p in &ns.props {
                out.push((Some(ns.name.as_str()), p));
            }
        }
        out
    }
}

/// Top-level reusable namespace inside a `.pc` document (e.g. `public namespace cyan { token ink = ... }`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamespaceDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<TokenDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<DocVariantDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_variants: Vec<TokenVariantBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<StyleBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<TriggerDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<NamedTransitionDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<NamespaceDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    /// Optional explicit target pragma (e.g. `html`, `dotwork/skin`, `three/scene`).
    /// `None` on pure token/style/trigger files means `any` (importable by all targets);
    /// `None` on files containing components defaults to `html`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<ImportDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<NamespaceDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<TokenDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<DocVariantDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_variants: Vec<TokenVariantBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<StyleBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<TriggerDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<NamedTransitionDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentDecl>,
    /// Top-level standalone frames/instances rendered directly on the canvas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<ElementNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PcFileKind {
    /// Untargeted pure token file (`token` and token `namespace` declarations only — shared across ALL engines).
    TokenFile,
    /// Engine-scoped library declaring reusable `style` mixins and `trigger`s (no renderable components/frames).
    StyleLibrary { target: String },
    /// Engine-scoped canvas declaring renderable `component`s and/or top-level artboard frames.
    Canvas { target: String },
}

impl Document {
    pub fn effective_target(&self) -> &str {
        if let Some(ref t) = self.target {
            t.as_str()
        } else if self.components.is_empty() && self.frames.is_empty() {
            "any"
        } else {
            "html"
        }
    }

    /// Classify this document into one of Paperclip's 3 clean file roles.
    pub fn classify_kind(&self) -> PcFileKind {
        let target = self.effective_target();
        if target == "any" {
            PcFileKind::TokenFile
        } else if self.components.is_empty() && self.frames.is_empty() {
            PcFileKind::StyleLibrary {
                target: target.to_string(),
            }
        } else {
            PcFileKind::Canvas {
                target: target.to_string(),
            }
        }
    }
}

/// Convert a Paperclip [`Expr`] into a plain JSON value for target lowerers and prop serialization.
pub fn expr_to_json_value(expr: &Expr) -> serde_json::Value {
    use serde_json::{Map, Value};
    match expr {
        Expr::Number(n) | Expr::Measurement { value: n, .. } => {
            if n.fract() == 0.0 && n.abs() < 1e12 {
                Value::from(*n as i64)
            } else {
                Value::from(*n)
            }
        }
        Expr::Bool(b) => Value::Bool(*b),
        Expr::HexColor(s) | Expr::Str(s) | Expr::Keyword(s) | Expr::Raw(s) => {
            Value::String(s.clone())
        }
        Expr::Reference(r) | Expr::Var(r) => Value::String(r.display()),
        Expr::List(items) => Value::Array(items.iter().map(expr_to_json_value).collect()),
        Expr::Map(entries) => {
            let mut m = Map::new();
            for (k, v) in entries {
                m.insert(k.clone(), expr_to_json_value(v));
            }
            Value::Object(m)
        }
        Expr::FunctionCall { name, args } => {
            let mut m = Map::new();
            m.insert("kind".to_string(), Value::String(name.clone()));
            for (i, a) in args.iter().enumerate() {
                let key = a.name.clone().unwrap_or_else(|| format!("arg{i}"));
                m.insert(key, expr_to_json_value(&a.value));
            }
            Value::Object(m)
        }
        Expr::Spaced(items) | Expr::Comma(items) => {
            Value::Array(items.iter().map(expr_to_json_value).collect())
        }
        Expr::Range { min, max } => Value::Array(vec![
            expr_to_json_value(min),
            expr_to_json_value(max),
        ]),
    }
}

/// Convert a duration expression (`0.4s`, `400ms`, or plain numeric seconds) into `f64` seconds.
pub fn expr_to_seconds(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Number(n) => Some(*n),
        Expr::Measurement { value, unit } => match unit.as_str() {
            "s" => Some(*value),
            "ms" => Some(*value / 1000.0),
            _ => Some(*value),
        },
        _ => None,
    }
}
