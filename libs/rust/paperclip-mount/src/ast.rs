//! Pure AST for Paperclip Mount (`.pcm`) v1 files.
//!
//! `.pcm` owns ONLY UI-to-state view binding (props, signals, wildcards, nested `each`
//! collections, conditional `when` submounts, and typed `extern` adapter slots).
//! It deliberately contains ZERO capability, security, declassification, spend, or repo-wall
//! syntax — those belong exclusively to Air Rail's `app.rail`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportDecl {
    pub path: String,
    pub alias: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubMountDecl {
    pub name: String,
    pub component: String,
    /// Optional required contexts (e.g. `["zenShell"]`) or machine targets
    /// (e.g. `["zenShell.shell"]`) verified as a subset of the enclosing mount's contexts.
    /// Empty means inherit all enclosing mount contexts.
    pub machines: Vec<String>,
    pub items: Vec<MountItem>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcmFile {
    #[serde(default)]
    pub imports: Vec<ImportDecl>,
    #[serde(default)]
    pub submounts: Vec<SubMountDecl>,
    pub mounts: Vec<MountDecl>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountDecl {
    pub component: String,
    /// One or more machine targets (e.g., `["settings.flow"]` or `["chat.flow", "composer.flow"]`).
    /// Empty on nested submounts that inherit the enclosing machine scope.
    pub machines: Vec<String>,
    /// Optional slot name when mounted inside a parent (`mount CreateBar at createSlot`).
    pub at_slot: Option<String>,
    pub items: Vec<MountItem>,
    /// True when `{ ... }` was explicitly written on this mount declaration.
    #[serde(default)]
    pub has_body: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MountItem {
    /// Explicit prop binding: `title <- ui.displayName | trimLabel`
    PropBind {
        prop: String,
        from: String,
        transforms: Vec<String>,
        span: Span,
    },
    /// Wildcard prop binding: `bind ui.*` (expanded deterministically against ui + machine manifests)
    WildcardBind { prefix: String, span: Span },
    /// Explicit signal binding: `on approve -> approveRequested(id: ui.selectedId)`
    SignalBind {
        signal: String,
        send: String,
        args: Vec<SignalArg>,
        auto_disable: bool,
        span: Span,
    },
    /// Wildcard signal binding: `on * -> *` (expanded against ui signals + machine in_facts;
    /// privileged targets are marked `privileged: true` so Air Rail rejects wildcard privilege escalation!)
    WildcardSignal { span: Span },
    /// Unconditional nested submount: `mount Sidebar at sidebarSlot { ... }`
    SubMount { mount: MountDecl, span: Span },
    /// Conditional submount: `when ui.creating mount CreateBar at createSlot { ... }`
    WhenMount {
        cond: String,
        mount: MountDecl,
        span: Span,
    },
    /// Discriminated union submount:
    /// `match preview.kind at previewSlot { component => mount QfPreviewComponent { ... } }`
    MatchMount {
        discriminant: String,
        slot: String,
        arms: Vec<MatchMountArm>,
        span: Span,
    },
    /// Collection binding supporting BOTH nested editorial hierarchies (`each ... { ... }`)
    /// AND variant-matched polymorphic rows (`each ... match kind { variant => Comp { ... } }`),
    /// with optional `.pc`-derived virtualization (`virtual`, `pin: <variant>`).
    EachBlock {
        slot: String,
        from: String,
        key: String,
        #[serde(default)]
        is_virtual: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pin_variants: Vec<String>,
        body: EachBody,
        span: Span,
    },
    /// Explicit typed escape-hatch slot for third-party UI adapters (e.g., Prism UI / StyleX):
    /// `slot customBody extern "@fourthplaces/prism-ui/RichEditorialBody" (from: ui.blocks)`
    ExternSlot {
        slot: String,
        adapter: String,
        from: Option<String>,
        transforms: Vec<String>,
        span: Span,
    },
    /// Declarative Craft #5 scrollport binding on a compiled `.pc` slot container:
    /// `scroll timelineSlot { pin: "bottom" scope: ui.transcriptKey snap: ui.scrollSnapSeq on away -> ui.transcriptScrolled }`
    ScrollBind {
        slot: String,
        pin: Option<String>,
        reveal: Option<String>,
        scope: Option<String>,
        snap: Option<String>,
        smooth: Option<String>,
        anchor: Option<String>,
        reset: Option<String>,
        on_away: Option<String>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EachBody {
    /// Nested inline block (optionally specifying a row component, e.g. `=> GroupCard { ... }`,
    /// a bodyless imported submount reference `=> RowPanel`, or inline `{ ... }`).
    Inline {
        component: Option<String>,
        items: Vec<MountItem>,
        #[serde(default)]
        has_body: bool,
    },
    /// Discriminated union match (`match kind { folder => FnFolderRow { ... } }`).
    Match {
        discriminant: String,
        arms: Vec<MatchArm>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchMountArm {
    pub variant: String,
    pub mount: MountDecl,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchArm {
    pub variant: String,
    pub component: String,
    pub items: Vec<MountItem>,
    #[serde(default)]
    pub has_body: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalArg {
    pub name: Option<String>,
    pub value: SignalArgValue,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalArgValue {
    Path(String),
    StringLit(String),
    BoolLit(bool),
    IntLit(i64),
}
