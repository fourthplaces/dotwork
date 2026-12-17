//! Target-agnostic Paperclip (`.pc`) AST with deterministic `source_id`s, byte/line-col spans,
//! and structured `docco` comments cleanly separated from runtime semantics.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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
    #[serde(alias = "string")]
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

impl DocAnnotation {
    /// Parse `(x, y, width, height)` from a `@frame(...)` annotation (supports both named
    /// `x: 0, y: 0, width: 393, height: 852` and positional `0, 0, 393, 852` arguments).
    pub fn frame_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        if self.name != "frame" || self.args.is_empty() {
            return None;
        }
        let mut x = None;
        let mut y = None;
        let mut w = None;
        let mut h = None;
        for (idx, arg) in self.args.iter().enumerate() {
            let val = arg.value.as_f64()?;
            if !val.is_finite() {
                return None;
            }
            match arg.name.as_deref() {
                Some("x") => x = Some(val),
                Some("y") => y = Some(val),
                Some("width") => w = Some(val),
                Some("height") => h = Some(val),
                None => match idx {
                    0 => x = Some(val),
                    1 => y = Some(val),
                    2 => w = Some(val),
                    3 => h = Some(val),
                    _ => {}
                },
                _ => {}
            }
        }
        Some((x?, y?, w?, h?))
    }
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

    pub fn frame_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        self.annotation("frame")?.frame_bounds()
    }

    pub fn string_annotation(&self, name: &str) -> Option<String> {
        self.annotation(name)
            .and_then(|a| a.args.first())
            .and_then(|arg| arg.value.as_str_like())
            .map(str::to_string)
    }

    pub fn string_list_annotation(&self, name: &str) -> Vec<String> {
        let Some(ann) = self.annotation(name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for arg in &ann.args {
            match &arg.value {
                Expr::List(items) => {
                    for item in items {
                        if let Some(s) = item.as_str_like() {
                            out.push(s.to_string());
                        }
                    }
                }
                other => {
                    if let Some(s) = other.as_str_like() {
                        out.push(s.to_string());
                    }
                }
            }
        }
        out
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

    pub fn number_annotation(&self, name: &str) -> Option<f64> {
        self.annotation(name)
            .and_then(|a| a.args.first())
            .and_then(|arg| arg.value.as_f64())
    }

    pub fn range_annotation(&self, name: &str) -> Option<[f64; 2]> {
        let ann = self.annotation(name)?;
        if let Some(first) = ann.args.first() {
            match &first.value {
                Expr::Range { min, max } => {
                    return match (min.as_f64(), max.as_f64()) {
                        (Some(a), Some(b)) => Some([a, b]),
                        _ => None,
                    };
                }
                Expr::List(items) if items.len() == 2 => {
                    return match (items[0].as_f64(), items[1].as_f64()) {
                        (Some(a), Some(b)) => Some([a, b]),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        if ann.args.len() >= 2 {
            if let (Some(a), Some(b)) = (ann.args[0].value.as_f64(), ann.args[1].value.as_f64()) {
                return Some([a, b]);
            }
        }
        None
    }
}

/// Built-in target-agnostic primitive & semantic design types for Paperclip's TypeScript-lite
/// Portable Core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrimitiveType {
    String,
    Int,
    Number,
    Bool,
    Color,
    Length,
    Percent,
    Angle,
    Insets,
    Vec2,
    Vec3,
    Seed,
    Asset,
    Slot,
}

impl PrimitiveType {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "string" => Some(Self::String),
            "int" => Some(Self::Int),
            "number" | "float" => Some(Self::Number),
            "bool" | "boolean" => Some(Self::Bool),
            "color" => Some(Self::Color),
            "length" => Some(Self::Length),
            "percent" => Some(Self::Percent),
            "angle" => Some(Self::Angle),
            "insets" => Some(Self::Insets),
            "vec2" => Some(Self::Vec2),
            "vec3" => Some(Self::Vec3),
            "seed" => Some(Self::Seed),
            "asset" => Some(Self::Asset),
            "slot" => Some(Self::Slot),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Int => "int",
            Self::Number => "number",
            Self::Bool => "bool",
            Self::Color => "color",
            Self::Length => "length",
            Self::Percent => "percent",
            Self::Angle => "angle",
            Self::Insets => "insets",
            Self::Vec2 => "vec2",
            Self::Vec3 => "vec3",
            Self::Seed => "seed",
            Self::Asset => "asset",
            Self::Slot => "slot",
        }
    }
}

/// Literal singleton value inside a [`TypeExpr`] (e.g. `"flex"`, `1`, `true`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum TypeLiteral {
    Str(String),
    Int(i64),
    Number(f64),
    Bool(bool),
}

impl TypeLiteral {
    pub fn format_inline(&self) -> String {
        match self {
            Self::Str(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
            Self::Int(i) => i.to_string(),
            Self::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e12 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Self::Bool(b) => b.to_string(),
        }
    }
}

/// Named field inside a [`TypeExpr::Record`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeField {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    pub ty: TypeExpr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Decl>,
    pub span: Span,
}

impl TypeField {
    pub fn constraint(&self, name: &str) -> Option<&Expr> {
        self.constraints
            .iter()
            .find(|c| c.name == name)
            .map(|c| &c.value)
    }
}

/// Target-agnostic TypeScript-lite Portable Core type expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TypeExpr {
    Primitive { primitive: PrimitiveType },
    Literal { value: TypeLiteral },
    Named { path: RefPath },
    Record { fields: Vec<TypeField> },
    Array { element: Box<TypeExpr> },
    Tuple { elements: Vec<TypeExpr> },
    Union { variants: Vec<TypeExpr> },
    Optional { inner: Box<TypeExpr> },
}

impl TypeExpr {
    pub fn format_inline(&self) -> String {
        match self {
            Self::Primitive { primitive } => primitive.as_str().to_string(),
            Self::Literal { value } => value.format_inline(),
            Self::Named { path } => path.display(),
            Self::Record { fields } => {
                if fields.is_empty() {
                    "{}".to_string()
                } else {
                    let parts: Vec<String> = fields
                        .iter()
                        .map(|f| {
                            let opt = if f.optional { "?" } else { "" };
                            format!("{}{}: {}", f.name, opt, f.ty.format_inline())
                        })
                        .collect();
                    format!("{{ {} }}", parts.join(", "))
                }
            }
            Self::Array { element } => match element.as_ref() {
                Self::Union { .. } | Self::Optional { .. } => {
                    format!("({})[]", element.format_inline())
                }
                _ => format!("{}[]", element.format_inline()),
            },
            Self::Tuple { elements } => {
                let parts: Vec<String> = elements.iter().map(Self::format_inline).collect();
                format!("[{}]", parts.join(", "))
            }
            Self::Union { variants } => variants
                .iter()
                .map(Self::format_inline)
                .collect::<Vec<_>>()
                .join(" | "),
            Self::Optional { inner } => match inner.as_ref() {
                Self::Union { .. } => format!("({})?", inner.format_inline()),
                _ => format!("{}?", inner.format_inline()),
            },
        }
    }

    /// Best-effort conversion from a legacy single-identifier `prop_type` string into a [`TypeExpr`].
    pub fn from_legacy_type_name(name: &str) -> Self {
        let trimmed = name.trim();
        if let Some(p) = PrimitiveType::from_name(trimmed) {
            return Self::Primitive { primitive: p };
        }
        match trimmed.to_ascii_lowercase().as_str() {
            "str" | "text" => Self::Primitive {
                primitive: PrimitiveType::String,
            },
            "f32" | "f64" | "size" => Self::Primitive {
                primitive: PrimitiveType::Number,
            },
            "colour" | "hex" => Self::Primitive {
                primitive: PrimitiveType::Color,
            },
            "deg" | "rad" => Self::Primitive {
                primitive: PrimitiveType::Angle,
            },
            _ => Self::Named {
                path: RefPath {
                    segments: trimmed.split('.').map(str::to_string).collect(),
                },
            },
        }
    }
}

/// Top-level or namespaced reusable type declaration (`public type Border = { ... }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    pub ty: TypeExpr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    pub span: Span,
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
    /// Optional explicit type annotation (`public token gap: length = 8px`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_expr: Option<TypeExpr>,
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
    /// True when declared with `?` (`prop border?: Border`) — optional and nullable.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// Optional explicit type annotation string (backwards-compatible projection of `type_expr`).
    /// When `None`, the type is inferred deterministically from `default` / `constraints`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prop_type: Option<String>,
    /// Structured TypeScript-lite type annotation (`prop layout: Layout`, `prop size: "sm" | "md"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_expr: Option<TypeExpr>,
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

    /// Return the explicit [`TypeExpr`] for this prop (falling back to converting legacy `prop_type`).
    pub fn effective_type_expr(&self) -> Option<TypeExpr> {
        self.type_expr
            .clone()
            .or_else(|| self.prop_type.as_deref().map(TypeExpr::from_legacy_type_name))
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
    /// Optional explicit boundary-piercing descendant target (`style global "blockquote"` on HTML,
    /// `style global "Button"` on SwiftUI, `style global "Text"` on Compose). Always host-anchored
    /// and validated per `TargetSchema` + audited by `style-global-escape`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extends: Vec<RefPath>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declarations: Vec<Decl>,
    /// Optional nested `style variant ...` / `style "::pseudo"` / `style global "..."` blocks
    /// declared inside a named `public style` block so exported styles carry their full state matrix.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested_styles: Vec<StyleBlock>,
    pub span: Span,
}

impl StyleBlock {
    pub fn is_base(&self) -> bool {
        self.variant_combos.is_empty() && self.pseudo.is_none() && self.global_target.is_none()
    }
}

/// Built-in target-agnostic portable trigger names accepted without declaration across
/// `target html`, `target swiftui`, `target compose`, and `public style` nested variants.
pub fn is_portable_trigger_name(name: &str) -> bool {
    matches!(
        name,
        "hover"
            | "press"
            | "active"
            | "focus"
            | "focusWithin"
            | "disabled"
            | "checked"
            | "open"
            | "dark"
            | "light"
            | "highContrast"
            | "reducedMotion"
            | "reduced_motion"
            | "reducedTransparency"
            | "rtl"
            | "compact"
            | "expanded"
    )
}

/// Target-agnostic universal query parsed from a structured `trigger { ... }` atom
/// (`viewport.width < 640px`, `container.width < 360px`, `system.contrast == "more"`,
/// `input.pointer == "coarse"`). Legal in untargeted `TokenFile`s (`target any`) and
/// lowered natively across Web CSS, SwiftUI (iPhone/iPad/macOS), Jetpack Compose, and Studio.
#[derive(Debug, Clone, PartialEq)]
pub enum UniversalQuery {
    ViewportWidth { op: String, value_px: f64 },
    ViewportHeight { op: String, value_px: f64 },
    ViewportOrientation(String),
    ContainerWidth { op: String, value_px: f64 },
    ContainerHeight { op: String, value_px: f64 },
    SystemColorScheme(String),
    SystemContrast(String),
    SystemReducedMotion(bool),
    SystemReducedTransparency(bool),
    SystemDirection(String),
    InputPointer(String),
    InputHover(bool),
}

fn trigger_expr_to_px(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Measurement { value, unit } => match unit.as_str() {
            "px" | "pt" | "dp" => Some(*value),
            "rem" | "em" => Some(*value * 16.0),
            _ => None,
        },
        Expr::Number(n) => Some(*n),
        _ => None,
    }
}

/// Parse a structured [`TriggerAtom`] into a target-agnostic [`UniversalQuery`].
pub fn parse_universal_query_atom(atom: &TriggerAtom) -> Option<UniversalQuery> {
    match atom {
        TriggerAtom::Compare { left, op, right } if left.segments.len() == 2 => {
            let ns = left.segments[0].as_str();
            let field = left.segments[1].as_str();
            let is_cmp = matches!(op.as_str(), "<" | "<=" | ">" | ">=" | "==" | "!=");
            let is_eq = matches!(op.as_str(), "==" | "!=");
            match (ns, field) {
                ("viewport", "width") if is_cmp => {
                    let v = trigger_expr_to_px(right)?;
                    Some(UniversalQuery::ViewportWidth {
                        op: op.clone(),
                        value_px: v,
                    })
                }
                ("viewport", "height") if is_cmp => {
                    let v = trigger_expr_to_px(right)?;
                    Some(UniversalQuery::ViewportHeight {
                        op: op.clone(),
                        value_px: v,
                    })
                }
                ("viewport", "orientation") if is_eq => {
                    let s = right.as_str_like()?.to_ascii_lowercase();
                    if matches!(s.as_str(), "portrait" | "landscape") {
                        let effective = if op == "!=" {
                            if s == "portrait" {
                                "landscape".to_string()
                            } else {
                                "portrait".to_string()
                            }
                        } else {
                            s
                        };
                        Some(UniversalQuery::ViewportOrientation(effective))
                    } else {
                        None
                    }
                }
                ("container", "width") if is_cmp => {
                    let v = trigger_expr_to_px(right)?;
                    Some(UniversalQuery::ContainerWidth {
                        op: op.clone(),
                        value_px: v,
                    })
                }
                ("container", "height") if is_cmp => {
                    let v = trigger_expr_to_px(right)?;
                    Some(UniversalQuery::ContainerHeight {
                        op: op.clone(),
                        value_px: v,
                    })
                }
                ("system", "colorScheme") if is_eq => {
                    let s = right.as_str_like()?.to_ascii_lowercase();
                    if matches!(s.as_str(), "dark" | "light") {
                        let effective = if op == "!=" {
                            if s == "dark" {
                                "light".to_string()
                            } else {
                                "dark".to_string()
                            }
                        } else {
                            s
                        };
                        Some(UniversalQuery::SystemColorScheme(effective))
                    } else {
                        None
                    }
                }
                ("system", "contrast") if is_eq => {
                    let s = right.as_str_like()?.to_ascii_lowercase();
                    if matches!(s.as_str(), "more" | "less" | "standard" | "high") {
                        let norm = if s == "high" { "more".to_string() } else { s };
                        Some(UniversalQuery::SystemContrast(norm))
                    } else {
                        None
                    }
                }
                ("system", "reducedMotion") if is_eq => {
                    let b = match right {
                        Expr::Bool(b) => *b,
                        _ => return None,
                    };
                    Some(UniversalQuery::SystemReducedMotion(if op == "!=" { !b } else { b }))
                }
                ("system", "reducedTransparency") if is_eq => {
                    let b = match right {
                        Expr::Bool(b) => *b,
                        _ => return None,
                    };
                    Some(UniversalQuery::SystemReducedTransparency(if op == "!=" {
                        !b
                    } else {
                        b
                    }))
                }
                ("system", "direction") if is_eq => {
                    let s = right.as_str_like()?.to_ascii_lowercase();
                    if matches!(s.as_str(), "rtl" | "ltr") {
                        let effective = if op == "!=" {
                            if s == "rtl" {
                                "ltr".to_string()
                            } else {
                                "rtl".to_string()
                            }
                        } else {
                            s
                        };
                        Some(UniversalQuery::SystemDirection(effective))
                    } else {
                        None
                    }
                }
                ("input", "pointer") if is_eq => {
                    let s = right.as_str_like()?.to_ascii_lowercase();
                    if matches!(s.as_str(), "coarse" | "fine" | "none") {
                        Some(UniversalQuery::InputPointer(s))
                    } else {
                        None
                    }
                }
                ("input", "hover") if is_eq => {
                    let b = match right {
                        Expr::Bool(b) => *b,
                        _ => return None,
                    };
                    Some(UniversalQuery::InputHover(if op == "!=" { !b } else { b }))
                }
                _ => None,
            }
        }
        TriggerAtom::Reference(path) if path.segments.len() == 2 => {
            match (path.segments[0].as_str(), path.segments[1].as_str()) {
                ("system", "reducedMotion") => Some(UniversalQuery::SystemReducedMotion(true)),
                ("system", "reducedTransparency") => {
                    Some(UniversalQuery::SystemReducedTransparency(true))
                }
                ("input", "hover") => Some(UniversalQuery::InputHover(true)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// True when a [`TriggerAtom`] is a target-agnostic universal query (`viewport.*`, `container.*`,
/// `system.*`, `input.*`) or a built-in portable trigger name (legal in untargeted `TokenFile`s).
pub fn is_universal_query_atom(atom: &TriggerAtom) -> bool {
    if parse_universal_query_atom(atom).is_some() {
        return true;
    }
    matches!(
        atom,
        TriggerAtom::Reference(path)
            if path.segments.len() == 1 && is_portable_trigger_name(&path.segments[0])
    )
}

/// True when every combo in a trigger list consists exclusively of target-agnostic universal queries.
pub fn is_universal_trigger_combos(combos: &[Vec<TriggerAtom>]) -> bool {
    !combos.is_empty()
        && combos
            .iter()
            .all(|combo| !combo.is_empty() && combo.iter().all(is_universal_query_atom))
}

/// Built-in lifecycle pose variant names (e.g. `style variant enter` paired with
/// `transition enter -> open`) that lower to `@starting-style` / SwiftUI `.transition` /
/// Compose `AnimatedVisibility` and are never exposed as manual public boolean props.
pub fn is_lifecycle_variant_name(name: &str) -> bool {
    matches!(name, "enter" | "exit")
}

/// Validate a `style global "<target>"` string against CSS breakout / HTML tag injection.
/// Allows all normal CSS selectors (`h1, h2`, `ul > li`, `a[href^="https"]`, `:not(.x)`) and
/// native control names (`Button`, `TextField`, `Text`, `Link`), while rejecting `{`, `}`, `;`,
/// `@`, `<`, comment tokens (`/*`, `*/`), control characters, and unbalanced `()` / `[]`.
pub fn validate_global_style_target(raw: &str) -> Result<&str, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("target cannot be empty");
    }
    if trimmed.contains("/*") || trimmed.contains("*/") {
        return Err("target cannot contain CSS comment delimiters (`/*` or `*/`)");
    }
    let mut paren_depth: i32 = 0;
    let mut bracket_depth: i32 = 0;
    for ch in trimmed.chars() {
        if ch.is_control() {
            return Err("target cannot contain control characters");
        }
        match ch {
            '{' | '}' | ';' | '@' | '<' => {
                return Err("target cannot contain `{`, `}`, `;`, `@`, or `<`");
            }
            '(' => paren_depth += 1,
            ')' => {
                paren_depth -= 1;
                if paren_depth < 0 {
                    return Err("target has unbalanced parentheses");
                }
            }
            '[' => bracket_depth += 1,
            ']' => {
                bracket_depth -= 1;
                if bracket_depth < 0 {
                    return Err("target has unbalanced brackets");
                }
            }
            _ => {}
        }
    }
    if paren_depth != 0 {
        return Err("target has unbalanced parentheses");
    }
    if bracket_depth != 0 {
        return Err("target has unbalanced brackets");
    }
    // Check each top-level comma-separated selector branch (outside `()` / `[]`) for
    // invalid host-escaping leading sibling combinators (`+`, `~`) or dangling combinators.
    let mut seg_start = 0usize;
    let mut p_depth: i32 = 0;
    let mut b_depth: i32 = 0;
    let bytes = trimmed.as_bytes();
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '(' => p_depth += 1,
            ')' => p_depth -= 1,
            '[' => b_depth += 1,
            ']' => b_depth -= 1,
            ',' if p_depth == 0 && b_depth == 0 => {
                validate_global_selector_branch(&trimmed[seg_start..idx])?;
                seg_start = idx + 1;
            }
            _ => {}
        }
    }
    let _ = bytes;
    validate_global_selector_branch(&trimmed[seg_start..])?;
    Ok(trimmed)
}

fn validate_global_selector_branch(branch: &str) -> Result<(), &'static str> {
    let b = branch.trim();
    if b.is_empty() {
        return Err("target contains an empty selector segment");
    }
    if b.starts_with('+') || b.starts_with('~') {
        return Err("target cannot start with `+` or `~` (sibling combinators escape outside the host)");
    }
    if let Some(rest) = b.strip_prefix('>') {
        let rest_trimmed = rest.trim();
        if rest_trimmed.is_empty()
            || rest_trimmed.starts_with('>')
            || rest_trimmed.starts_with('+')
            || rest_trimmed.starts_with('~')
        {
            return Err("target starting with `>` must be followed by a valid child selector");
        }
    }
    if b.ends_with('>') || b.ends_with('+') || b.ends_with('~') {
        return Err("target cannot end with a dangling combinator (`>`, `+`, or `~`)");
    }
    Ok(())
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
    let is_functional_pseudo_el = (trimmed.starts_with("::part(")
        || trimmed.starts_with("::highlight(")
        || trimmed.starts_with("::view-transition-group(")
        || trimmed.starts_with("::view-transition-image-pair(")
        || trimmed.starts_with("::view-transition-old(")
        || trimmed.starts_with("::view-transition-new("))
        && trimmed.ends_with(')');
    if !is_functional_pseudo_el
        && trimmed.chars().any(|c| c.is_whitespace() || matches!(c, '>' | '+' | '~' | ',' | '.' | '#' | '*' | '[' | ']' | '&'))
    {
        return Err((
            format!("Invalid pseudo selector `\"{trimmed}\"`: combinators and cascade selectors are forbidden in Paperclip."),
            Some("Only self-targeting pseudo-elements (`::placeholder`, `::before`, `::after`) and pseudo-classes (`:hover`, `:focus-visible`) are allowed. For explicit third-party descendant styling inside a slot or public style, use `style global \"...\"`.".to_string()),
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
    let valid_pseudo_element = is_functional_pseudo_el
        || matches!(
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
                | "::details-content"
                | "::cue"
                | "::view-transition"
        )
        || ((trimmed.starts_with("::-webkit-") || trimmed.starts_with("::-moz-"))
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
            | ":user-invalid"
            | ":user-valid"
            | ":required"
            | ":optional"
            | ":default"
            | ":in-range"
            | ":out-of-range"
            | ":autofill"
            | ":open"
            | ":popover-open"
            | ":modal"
            | ":fullscreen"
            | ":target"
            | ":empty"
            | ":first-child"
            | ":last-child"
            | ":only-child"
            | ":first-of-type"
            | ":last-of-type"
            | ":only-of-type"
            | ":visited"
            | ":link"
    );

    if valid_pseudo_element || valid_pseudo_class {
        Ok(())
    } else {
        Err((
            format!("Unsupported pseudo selector `\"{trimmed}\"` in `style` block."),
            Some("Supported pseudo-elements include `::placeholder`, `::before`, `::after`, `::details-content`, `::part(...)`, `::view-transition-*`, `::-webkit-scrollbar*`; for state/structural selectors like `:nth-child(2n)` or `:has(...)`, define a named `variant` with `trigger { ... }`.".to_string()),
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
    /// Optional reference to a named reusable `public transition` preset (`extends motion.hoverLift`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<RefPath>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Decl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<BlendStopDecl>,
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
    /// Optional inline segment curve (`28% -> lift with spring(0.48s, bounce: 0.24)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlendDecl {
    pub id: String,
    pub driver: String,
    /// Optional human-readable track name (`blend time float { ... }`, matching `div <name>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<Decl>,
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
pub struct SignalParam {
    pub name: String,
    pub param_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_expr: Option<TypeExpr>,
    #[serde(default)]
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalDecl {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<SignalParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    #[serde(default)]
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalForward {
    pub event: String,
    pub target: String,
    #[serde(default)]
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
    pub signals: Vec<SignalForward>,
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
        #[serde(default)]
        span: Span,
    },
    Slot {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        styles: Vec<StyleBlock>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ChildNode>,
        #[serde(default)]
        span: Span,
    },
    Insert {
        id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<ChildNode>,
        #[serde(default)]
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentDecl {
    pub id: String,
    pub is_public: bool,
    pub name: String,
    /// Optional shared `public type <Name>Props = { ... }` contract implemented by this
    /// target-specialized component (`public component FilterChip implements api.FilterChipProps`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implements: Option<RefPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<DocComment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<ScriptDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<PropDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<SignalDecl>,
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

    /// True when this component is a declaration-only external component (`script(...)` with no `.pc` `render` body).
    pub fn is_external(&self) -> bool {
        self.render.is_none() && !self.scripts.is_empty()
    }

    /// Primary external package/module specifier (`script(src: "...")`) for an external component.
    pub fn external_source(&self) -> Option<&str> {
        if !self.is_external() {
            return None;
        }
        self.scripts.iter().find_map(|s| {
            s.args
                .iter()
                .find(|(k, _)| k == "src")
                .and_then(|(_, v)| v.as_str_like())
        })
    }

    /// Allowed wrapper style groups declared via `@editableStyleGroups("layout", "spacing", "sizing")`.
    pub fn editable_style_groups(&self) -> Vec<String> {
        self.doc
            .as_ref()
            .map(|d| d.string_list_annotation("editableStyleGroups"))
            .unwrap_or_default()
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
    pub types: Vec<TypeDecl>,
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

/// Inline lint allowance directive parsed from `// pc-allow(<rule1>, <rule2>): <reason>` comments.
/// Preserved across AST mutations and deterministic serialization (`pc-fmt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LintAllowDirective {
    /// Rule IDs explicitly allowed (e.g. `["no-magic-spacing"]`). Empty when malformed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Required human-readable justification after `:`. Empty when malformed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// Original raw comment body (without leading `//`) for diagnostics when malformed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// 1-based line where the comment appeared.
    pub line: usize,
    /// 1-based line the directive applies to (same line if trailing, or next non-empty code line).
    pub target_line: usize,
    /// Optional AST node id this directive is bound to so `serialize_document` round-trips it cleanly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(default)]
    pub span: Span,
}

impl LintAllowDirective {
    pub fn format_comment(&self) -> String {
        if let Some(ref raw) = self.raw {
            if self.rules.is_empty() || self.reason.is_empty() {
                return format!("// {raw}");
            }
        }
        format!("// pc-allow({}): {}", self.rules.join(", "), self.reason)
    }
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
    pub types: Vec<TypeDecl>,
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
    /// Inline `// pc-allow(<rule>): <reason>` directives captured for linting and round-trip formatting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lint_allows: Vec<LintAllowDirective>,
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

fn collect_style_block_ids(sb: &StyleBlock, out: &mut std::collections::HashSet<String>) {
    if !sb.id.is_empty() {
        out.insert(sb.id.clone());
    }
    for decl in &sb.declarations {
        if !decl.id.is_empty() {
            out.insert(decl.id.clone());
        }
    }
    for nested in &sb.nested_styles {
        collect_style_block_ids(nested, out);
    }
}

fn collect_override_ids(ov: &OverrideNode, out: &mut std::collections::HashSet<String>) {
    if !ov.id.is_empty() {
        out.insert(ov.id.clone());
    }
    for sb in &ov.styles {
        collect_style_block_ids(sb, out);
    }
}

fn collect_child_ids(child: &ChildNode, out: &mut std::collections::HashSet<String>) {
    match child {
        ChildNode::Element(el) => collect_element_ids(el, out),
        ChildNode::Text { id, styles, .. } => {
            if !id.is_empty() {
                out.insert(id.clone());
            }
            for sb in styles {
                collect_style_block_ids(sb, out);
            }
        }
        ChildNode::Slot {
            id,
            styles,
            children,
            ..
        } => {
            if !id.is_empty() {
                out.insert(id.clone());
            }
            for sb in styles {
                collect_style_block_ids(sb, out);
            }
            for ch in children {
                collect_child_ids(ch, out);
            }
        }
        ChildNode::Insert { id, children, .. } => {
            if !id.is_empty() {
                out.insert(id.clone());
            }
            for ch in children {
                collect_child_ids(ch, out);
            }
        }
    }
}

/// Collect every AST node ID inside an [`ElementNode`] subtree (elements, text, slots, inserts,
/// overrides, style blocks, nested styles, and style declarations).
pub fn collect_element_ids(el: &ElementNode, out: &mut std::collections::HashSet<String>) {
    if !el.id.is_empty() {
        out.insert(el.id.clone());
    }
    for sb in &el.styles {
        collect_style_block_ids(sb, out);
    }
    for ov in &el.overrides {
        collect_override_ids(ov, out);
    }
    for ch in &el.children {
        collect_child_ids(ch, out);
    }
}

fn collect_decl_ids(decls: &[Decl], out: &mut std::collections::HashSet<String>) {
    for decl in decls {
        if !decl.id.is_empty() {
            out.insert(decl.id.clone());
        }
    }
}

fn collect_type_expr_ids(ty: &TypeExpr, out: &mut std::collections::HashSet<String>) {
    match ty {
        TypeExpr::Record { fields } => {
            for field in fields {
                collect_decl_ids(&field.constraints, out);
                collect_type_expr_ids(&field.ty, out);
            }
        }
        TypeExpr::Array { element } => collect_type_expr_ids(element, out),
        TypeExpr::Tuple { elements } | TypeExpr::Union { variants: elements } => {
            for el in elements {
                collect_type_expr_ids(el, out);
            }
        }
        TypeExpr::Optional { inner } => collect_type_expr_ids(inner, out),
        TypeExpr::Primitive { .. } | TypeExpr::Literal { .. } | TypeExpr::Named { .. } => {}
    }
}

fn collect_type_decl_ids(td: &TypeDecl, out: &mut std::collections::HashSet<String>) {
    if !td.id.is_empty() {
        out.insert(td.id.clone());
    }
    collect_type_expr_ids(&td.ty, out);
}

fn collect_font_decl_ids(fd: &FontDecl, out: &mut std::collections::HashSet<String>) {
    if !fd.id.is_empty() {
        out.insert(fd.id.clone());
    }
    collect_decl_ids(&fd.props, out);
}

fn collect_prop_decl_ids(pd: &PropDecl, out: &mut std::collections::HashSet<String>) {
    if !pd.id.is_empty() {
        out.insert(pd.id.clone());
    }
    collect_decl_ids(&pd.constraints, out);
    if let Some(ref ty) = pd.type_expr {
        collect_type_expr_ids(ty, out);
    }
}

fn collect_namespace_ids(ns: &NamespaceDecl, out: &mut std::collections::HashSet<String>) {
    if !ns.id.is_empty() {
        out.insert(ns.id.clone());
    }
    for td in &ns.types {
        collect_type_decl_ids(td, out);
    }
    for t in &ns.tokens {
        out.insert(t.id.clone());
        if let Some(ref ty) = t.type_expr {
            collect_type_expr_ids(ty, out);
        }
    }
    for f in &ns.fonts {
        collect_font_decl_ids(f, out);
    }
    for v in &ns.variants {
        out.insert(v.id.clone());
    }
    for tv in &ns.token_variants {
        out.insert(tv.id.clone());
        for ov in &tv.overrides {
            out.insert(ov.id.clone());
        }
    }
    for sb in &ns.styles {
        collect_style_block_ids(sb, out);
    }
    for tr in &ns.triggers {
        out.insert(tr.id.clone());
    }
    for tr in &ns.transitions {
        out.insert(tr.id.clone());
        collect_decl_ids(&tr.props, out);
    }
    for sub in &ns.namespaces {
        collect_namespace_ids(sub, out);
    }
}

/// Collect every AST node ID across an entire [`Document`] so cloning or inserting new nodes can
/// guarantee globally unique IDs across all node kinds.
pub fn collect_document_ids(doc: &Document) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    if !doc.id.is_empty() {
        out.insert(doc.id.clone());
    }
    for imp in &doc.imports {
        out.insert(imp.id.clone());
    }
    for ns in &doc.namespaces {
        collect_namespace_ids(ns, &mut out);
    }
    for ty in &doc.types {
        collect_type_decl_ids(ty, &mut out);
    }
    for tok in &doc.tokens {
        out.insert(tok.id.clone());
        if let Some(ref ty) = tok.type_expr {
            collect_type_expr_ids(ty, &mut out);
        }
    }
    for f in &doc.fonts {
        collect_font_decl_ids(f, &mut out);
    }
    for v in &doc.variants {
        out.insert(v.id.clone());
    }
    for tv in &doc.token_variants {
        out.insert(tv.id.clone());
        for ov in &tv.overrides {
            out.insert(ov.id.clone());
        }
    }
    for sb in &doc.styles {
        collect_style_block_ids(sb, &mut out);
    }
    for tr in &doc.triggers {
        out.insert(tr.id.clone());
    }
    for tr in &doc.transitions {
        out.insert(tr.id.clone());
        collect_decl_ids(&tr.props, &mut out);
    }
    for comp in &doc.components {
        out.insert(comp.id.clone());
        for sc in &comp.scripts {
            out.insert(sc.id.clone());
        }
        for p in &comp.props {
            collect_prop_decl_ids(p, &mut out);
        }
        for pns in &comp.namespaces {
            out.insert(pns.id.clone());
            for p in &pns.props {
                collect_prop_decl_ids(p, &mut out);
            }
        }
        for v in &comp.variants {
            out.insert(v.id.clone());
        }
        for tr in &comp.transitions {
            out.insert(tr.id.clone());
            collect_decl_ids(&tr.props, &mut out);
        }
        for bl in &comp.blends {
            out.insert(bl.id.clone());
            collect_decl_ids(&bl.props, &mut out);
        }
        if let Some(ref render) = comp.render {
            collect_element_ids(render, &mut out);
        }
    }
    for frame in &doc.frames {
        collect_element_ids(frame, &mut out);
    }
    out
}

fn fresh_ast_id(
    base: &str,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
    counter: &mut usize,
) -> String {
    let stem = if base.is_empty() { "node" } else { base };
    loop {
        *counter += 1;
        let cand = format!("{stem}_{suffix}_{}", *counter);
        if used.insert(cand.clone()) {
            return cand;
        }
    }
}

fn reid_style_block(
    sb: &mut StyleBlock,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
    counter: &mut usize,
) {
    sb.id = fresh_ast_id(&sb.id, suffix, used, counter);
    sb.span = Span::default();
    for decl in &mut sb.declarations {
        decl.id = fresh_ast_id(&decl.id, suffix, used, counter);
        decl.span = Span::default();
    }
    for nested in &mut sb.nested_styles {
        reid_style_block(nested, suffix, used, counter);
    }
}

fn reid_override(
    ov: &mut OverrideNode,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
    counter: &mut usize,
) {
    ov.id = fresh_ast_id(&ov.id, suffix, used, counter);
    ov.span = Span::default();
    for sb in &mut ov.styles {
        reid_style_block(sb, suffix, used, counter);
    }
}

fn reid_child(
    child: &mut ChildNode,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
    counter: &mut usize,
) {
    match child {
        ChildNode::Element(el) => reid_element_rec(el, suffix, used, counter),
        ChildNode::Text {
            id, styles, span, ..
        } => {
            *id = fresh_ast_id(id, suffix, used, counter);
            *span = Span::default();
            for sb in styles {
                reid_style_block(sb, suffix, used, counter);
            }
        }
        ChildNode::Slot {
            id,
            styles,
            children,
            span,
            ..
        } => {
            *id = fresh_ast_id(id, suffix, used, counter);
            *span = Span::default();
            for sb in styles {
                reid_style_block(sb, suffix, used, counter);
            }
            for ch in children {
                reid_child(ch, suffix, used, counter);
            }
        }
        ChildNode::Insert {
            id,
            children,
            span,
            ..
        } => {
            *id = fresh_ast_id(id, suffix, used, counter);
            *span = Span::default();
            for ch in children {
                reid_child(ch, suffix, used, counter);
            }
        }
    }
}

fn reid_element_rec(
    el: &mut ElementNode,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
    counter: &mut usize,
) {
    el.id = fresh_ast_id(&el.id, suffix, used, counter);
    el.span = Span::default();
    for sb in &mut el.styles {
        reid_style_block(sb, suffix, used, counter);
    }
    for ov in &mut el.overrides {
        reid_override(ov, suffix, used, counter);
    }
    for ch in &mut el.children {
        reid_child(ch, suffix, used, counter);
    }
}

/// Assign guaranteed-unique AST IDs to every ID-bearing node in a cloned [`ElementNode`] subtree
/// (elements, text, slots, inserts, overrides, style blocks, nested styles, and declarations)
/// against `used`, registering each newly allocated ID into `used`.
pub fn reid_element_subtree(
    el: &mut ElementNode,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
) {
    let mut counter = 0usize;
    reid_element_rec(el, suffix, used, &mut counter);
}

/// Assign guaranteed-unique AST IDs to every ID-bearing node in a cloned [`ChildNode`] subtree
/// against `used`, registering each newly allocated ID into `used`.
pub fn reid_child_subtree(
    child: &mut ChildNode,
    suffix: &str,
    used: &mut std::collections::HashSet<String>,
) {
    let mut counter = 0usize;
    reid_child(child, suffix, used, &mut counter);
}

#[cfg(test)]
mod ast_id_tests {
    use super::*;
    use crate::parser::parse_document;

    #[test]
    fn reid_element_subtree_allocates_disjoint_ids_across_all_node_kinds() {
        let src = r#"
public component Card {
  render div root {
    style {
      padding: 8px
    }
    override title {
      style {
        color: #112233
      }
    }
    text "Hello" {
      style {
        font-size: 14px
      }
    }
    slot body {
      style {
        gap: 4px
      }
      div fallback
    }
    insert footer {
      text "Bye"
    }
  }
}
"#;
        let doc = parse_document(src, "card.pc").expect("parse card.pc");
        let orig_ids = collect_document_ids(&doc);
        let mut used = orig_ids.clone();
        let mut cloned = doc.components[0].render.clone().expect("render root");
        reid_element_subtree(&mut cloned, "copy", &mut used);

        let mut cloned_ids = std::collections::HashSet::new();
        collect_element_ids(&cloned, &mut cloned_ids);
        assert!(cloned_ids.len() >= 10, "expected all nested AST nodes to carry IDs");
        assert!(
            orig_ids.is_disjoint(&cloned_ids),
            "cloned subtree must share zero AST IDs with the original document"
        );
    }
}
