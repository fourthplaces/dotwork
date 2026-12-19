//! Strict, deep-typed, scope-aware resolver for `.pcm` mounts against `ui.manifest.v1` +
//! `machine.manifest.v1`.
//!
//! Guarantees:
//! 1. Validates every mounted context/machine (`<ctx>.<machine>`), UI component, port kind
//!    (`prop`/`variant`/`slot`/`signal`), view, recursive struct field path, collection element
//!    type, collection `key`, `match` discriminant/variant, `in_fact`, and outgoing fact payload!
//! 2. Automatically derives synthetic `<signal>Disabled` boolean props from declared UI signals
//!    and validates `param_order` permutations against `ui.manifest.v1`.
//! 3. Uses one canonical single-source path resolution for both runtime access and
//!    `binding.evidence.v1` (eliminating multi-context misqualification).
//! 4. Enforces one unified generated-property collision table across props, slots, handlers,
//!    and automatic `<signal>Disabled` gates (`TS1117` prevention).
//! 5. Records explicit `mounted_instances` and per-instance `ResolvedEdge` entries so Air Rail
//!    independently verifies `RAIL-DEAD-CONTROL`, `RAIL-MOUNT-UI`, and `RAIL-MOUNT-EVENT` on
//!    every root AND nested/repeated component instance!

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ast::{EachBody, MountDecl, MountItem, PcmFile, SignalArg, SignalArgValue, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveDiagnostic {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for ResolveDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] line {}, col {}: {}",
            self.code, self.span.line, self.span.col, self.message
        )
    }
}

#[derive(Debug, Clone)]
pub struct UiPortInfo {
    pub kind: String, // "prop" | "variant" | "signal" | "slot"
    pub params: Vec<String>,
    pub param_types: BTreeMap<String, String>,
    pub sink: Option<String>,
    pub extern_adapter: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct UiComponentInfo {
    pub ports: BTreeMap<String, UiPortInfo>,
    pub extern_adapter: Option<String>,
}

impl UiComponentInfo {
    /// Checks whether `name` is an explicit prop/variant OR a synthetic `<signal>Disabled` boolean
    /// prop derived from a declared UI signal (matching `paperclip-html` React codegen!).
    /// If the manifest explicitly declares `name` as a non-prop port (e.g. `slot` or `signal`),
    /// returns `false` immediately so synthetic Disabled never overrides an explicit slot contract.
    pub fn has_prop_or_synthetic_disabled(&self, name: &str) -> bool {
        if let Some(p) = self.ports.get(name) {
            return p.kind == "prop" || p.kind == "variant";
        }
        if let Some(sig_base) = name.strip_suffix("Disabled") {
            if let Some(sig) = self.ports.get(sig_base) {
                if sig.kind == "signal" {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Debug, Clone)]
pub enum MachineTypeDef {
    Struct(BTreeMap<String, String>),
    Enum(Vec<String>),
}

#[derive(Debug, Clone, Default)]
pub struct MachineViewInfo {
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct MachineFactInfo {
    pub fields: BTreeMap<String, String>,
    pub privileged: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MachineContextInfo {
    pub machines: BTreeSet<String>,
    pub types: BTreeMap<String, MachineTypeDef>,
    pub views: BTreeMap<String, MachineViewInfo>,
    pub in_facts: BTreeMap<String, MachineFactInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct ManifestIndex {
    pub components: BTreeMap<String, UiComponentInfo>,
    pub contexts: BTreeMap<String, MachineContextInfo>,
    pub has_ui_manifests: bool,
    pub has_machine_manifests: bool,
}

impl ManifestIndex {
    pub fn from_manifests(
        ui_manifests: &[Value],
        machine_manifests: &[Value],
    ) -> Result<Self, String> {
        let mut idx = Self {
            has_ui_manifests: !ui_manifests.is_empty(),
            has_machine_manifests: !machine_manifests.is_empty(),
            ..Default::default()
        };
        for ui in ui_manifests {
            let schema = ui.get("schema").and_then(Value::as_str).unwrap_or("");
            if schema != "ui.manifest.v1" {
                return Err(format!("expected `ui.manifest.v1` schema, got `{schema}`"));
            }
            if let Some(comps) = ui.get("components").and_then(Value::as_object) {
                for (cname, cval) in comps {
                    let mut info = UiComponentInfo {
                        ports: BTreeMap::new(),
                        extern_adapter: cval
                            .get("extern_adapter")
                            .and_then(Value::as_str)
                            .map(|s| s.to_string()),
                    };
                    if let Some(ports) = cval.get("ports").and_then(Value::as_object) {
                        for (pname, pval) in ports {
                            let kind = pval
                                .get("kind")
                                .and_then(Value::as_str)
                                .unwrap_or("prop")
                                .to_string();
                            let mut param_types = BTreeMap::new();
                            if let Some(po) = pval.get("params").and_then(Value::as_object) {
                                for (k, v) in po {
                                    if let Some(ts) = v.as_str() {
                                        param_types.insert(k.clone(), ts.to_string());
                                    }
                                }
                            }
                            let params: Vec<String> = if let Some(order_val) =
                                pval.get("param_order")
                            {
                                let Some(arr) = order_val.as_array() else {
                                    return Err(format!(
                                        "ui.manifest.v1 port '{cname}.{pname}' `param_order` must be an array of strings"
                                    ));
                                };
                                let mut ordered = Vec::with_capacity(arr.len());
                                let mut seen = BTreeSet::new();
                                for item in arr {
                                    let Some(s) = item.as_str() else {
                                        return Err(format!(
                                            "ui.manifest.v1 port '{cname}.{pname}' `param_order` contains non-string entry"
                                        ));
                                    };
                                    if !seen.insert(s.to_string()) {
                                        return Err(format!(
                                            "ui.manifest.v1 port '{cname}.{pname}' `param_order` contains duplicate parameter '{s}'"
                                        ));
                                    }
                                    ordered.push(s.to_string());
                                }
                                let param_keys: BTreeSet<String> =
                                    param_types.keys().cloned().collect();
                                if seen != param_keys {
                                    return Err(format!(
                                        "ui.manifest.v1 port '{cname}.{pname}' `param_order` ({ordered:?}) must be an exact permutation of `params` ({param_keys:?})"
                                    ));
                                }
                                ordered
                            } else {
                                param_types.keys().cloned().collect()
                            };
                            let sink = pval
                                .get("sink")
                                .and_then(Value::as_str)
                                .map(|s| s.to_string());
                            let extern_adapter = pval
                                .get("extern_adapter")
                                .and_then(Value::as_str)
                                .map(|s| s.to_string());
                            info.ports.insert(
                                pname.clone(),
                                UiPortInfo {
                                    kind,
                                    params,
                                    param_types,
                                    sink,
                                    extern_adapter,
                                },
                            );
                        }
                    }
                    idx.components.insert(cname.clone(), info);
                }
            }
        }

        for mach in machine_manifests {
            let schema = mach.get("schema").and_then(Value::as_str).unwrap_or("");
            if schema != "machine.manifest.v1" {
                return Err(format!(
                    "expected `machine.manifest.v1` schema, got `{schema}`"
                ));
            }
            let Some(ctx_name) = mach.get("context").and_then(Value::as_str) else {
                return Err("machine.manifest.v1 missing `context` string".into());
            };
            let mut ctx_info = MachineContextInfo::default();
            if let Some(machines_obj) = mach.get("machines").and_then(Value::as_object) {
                for mname in machines_obj.keys() {
                    ctx_info.machines.insert(mname.clone());
                }
            }
            if let Some(types_obj) = mach.get("types").and_then(Value::as_object) {
                for (tname, tval) in types_obj {
                    let kind = tval.get("kind").and_then(Value::as_str).unwrap_or("");
                    match kind {
                        "struct" => {
                            let mut fields = BTreeMap::new();
                            if let Some(fobj) = tval.get("fields").and_then(Value::as_object) {
                                for (fname, ftype) in fobj {
                                    if let Some(ts) = ftype.as_str() {
                                        fields.insert(fname.clone(), ts.to_string());
                                    }
                                }
                            }
                            ctx_info
                                .types
                                .insert(tname.clone(), MachineTypeDef::Struct(fields));
                        }
                        "enum" => {
                            let variants = tval
                                .get("variants")
                                .and_then(Value::as_array)
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(Value::as_str)
                                        .map(String::from)
                                        .collect()
                                })
                                .unwrap_or_default();
                            ctx_info
                                .types
                                .insert(tname.clone(), MachineTypeDef::Enum(variants));
                        }
                        _ => {}
                    }
                }
            }
            if let Some(views) = mach.get("views").and_then(Value::as_object) {
                for (vname, vval) in views {
                    let mut vinfo = MachineViewInfo::default();
                    if let Some(fields) = vval.get("fields").and_then(Value::as_object) {
                        for (fname, ftype) in fields {
                            if let Some(ts) = ftype.as_str() {
                                vinfo.fields.insert(fname.clone(), ts.to_string());
                            }
                        }
                    }
                    ctx_info.views.insert(vname.clone(), vinfo);
                }
            }
            if let Some(facts) = mach.get("in_facts").and_then(Value::as_array) {
                for fval in facts {
                    let Some(fname) = fval.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let mut fields = BTreeMap::new();
                    if let Some(fobj) = fval.get("fields").and_then(Value::as_object) {
                        for (k, v) in fobj {
                            if let Some(ts) = v.as_str() {
                                fields.insert(k.clone(), ts.to_string());
                            }
                        }
                    }
                    let privileged = fval
                        .get("privileged")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        || fval
                            .get("irreversible")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                    ctx_info
                        .in_facts
                        .insert(fname.to_string(), MachineFactInfo { fields, privileged });
                }
            }
            idx.contexts.insert(ctx_name.to_string(), ctx_info);
        }

        Ok(idx)
    }
}

/// Identifies one concrete mounted UI component instance inside a `.pcm` tree (root, `when`,
/// `each` row, or `match` arm) so Air Rail verifies required controls per instance!
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountedInstanceEvidence {
    pub instance: String,
    pub component: String,
}

/// Canonical factual edge matching `binding.evidence.v1` 1:1.
/// Note: NO `declassified` boolean here — policy decisions belong strictly in Air Rail!
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedEdge {
    pub instance: String,
    pub from: String,
    pub to: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transforms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extern_adapter: Option<String>,
    pub wildcard: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wildcard_pattern: Option<String>,
    pub privileged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sink: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedPropBind {
    pub prop: String,
    pub from: String,
    pub transforms: Vec<String>,
    pub wildcard: bool,
    pub is_url_sink: bool,
    pub value_type: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ResolvedPayloadValue {
    Path(String),
    StringLit(String),
    BoolLit(bool),
    IntLit(i64),
    NullLit,
    SignalParam(String),
}

#[derive(Debug, Clone)]
pub struct ResolvedPayloadField {
    pub key: String,
    pub value: ResolvedPayloadValue,
}

#[derive(Debug, Clone)]
pub struct ResolvedSignalBind {
    pub signal: String,
    pub send: String,
    pub owner_ctx: String,
    pub fact_name: String,
    pub fact_fields: BTreeMap<String, String>,
    pub payload_fields: Vec<ResolvedPayloadField>,
    pub signal_params: Vec<String>,
    pub auto_disable: bool,
    pub wildcard: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedWhenMount {
    pub cond: String,
    pub mount: ResolvedMount,
}

#[derive(Debug, Clone)]
pub struct ResolvedMatchMountArm {
    pub variant: String,
    pub mount: ResolvedMount,
}

#[derive(Debug, Clone)]
pub struct ResolvedMatchMount {
    pub discriminant: String,
    pub slot: String,
    pub arms: Vec<ResolvedMatchMountArm>,
}

#[derive(Debug, Clone)]
pub enum ResolvedEachBody {
    Inline {
        component: Option<String>,
        props: Vec<ResolvedPropBind>,
        signals: Vec<ResolvedSignalBind>,
        sub_mounts: Vec<ResolvedMount>,
        when_mounts: Vec<ResolvedWhenMount>,
        match_mounts: Vec<ResolvedMatchMount>,
        nested_each: Vec<ResolvedEach>,
        extern_slots: Vec<ResolvedExternSlot>,
    },
    Match {
        discriminant: String,
        arms: Vec<ResolvedMatchArm>,
    },
}

#[derive(Debug, Clone)]
pub struct ResolvedMatchArm {
    pub variant: String,
    pub component: String,
    pub props: Vec<ResolvedPropBind>,
    pub signals: Vec<ResolvedSignalBind>,
    pub sub_mounts: Vec<ResolvedMount>,
    pub when_mounts: Vec<ResolvedWhenMount>,
    pub match_mounts: Vec<ResolvedMatchMount>,
    pub nested_each: Vec<ResolvedEach>,
    pub extern_slots: Vec<ResolvedExternSlot>,
}

#[derive(Debug, Clone)]
pub struct ResolvedEach {
    pub slot: String,
    pub from: String,
    pub key: String,
    pub body: ResolvedEachBody,
}

#[derive(Debug, Clone)]
pub struct ResolvedExternSlot {
    pub slot: String,
    pub adapter: String,
    pub from: Option<String>,
    pub transforms: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedMount {
    pub component: String,
    pub machines: Vec<String>,
    pub primary_context: String,
    pub at_slot: Option<String>,
    pub props: Vec<ResolvedPropBind>,
    pub signals: Vec<ResolvedSignalBind>,
    pub sub_mounts: Vec<ResolvedMount>,
    pub when_mounts: Vec<ResolvedWhenMount>,
    pub match_mounts: Vec<ResolvedMatchMount>,
    pub each_blocks: Vec<ResolvedEach>,
    pub extern_slots: Vec<ResolvedExternSlot>,
    /// Every mounted component instance in this subtree (root + nested `when` / `each` / `match`).
    pub mounted_instances: Vec<MountedInstanceEvidence>,
    /// Complete flattened list of EVERY dataflow and signal edge in this mount subtree.
    pub edges: Vec<ResolvedEdge>,
    /// Distinct wildcard expansions recorded for reviewer diffs.
    pub expanded_wildcards: Vec<String>,
    /// True ONLY when resolved against non-empty `ui.manifest.v1` AND `machine.manifest.v1`.
    pub manifest_verified: bool,
}

pub fn is_raw_html_port(port_name: &str) -> bool {
    let lower = port_name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "rawhtml"
            | "raw_html"
            | "innerhtml"
            | "inner_html"
            | "outerhtml"
            | "outer_html"
            | "unsafehtml"
            | "unsafe_html"
            | "srcdoc"
            | "src_doc"
            | "dangerouslysetinnerhtml"
    )
}

pub fn is_url_like_port(port_name: &str) -> bool {
    if is_raw_html_port(port_name) {
        return false;
    }
    let lower = port_name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "href"
            | "src"
            | "action"
            | "formaction"
            | "form_action"
            | "url"
            | "urlhref"
            | "url_href"
            | "link"
            | "linkhref"
            | "link_href"
            | "doclink"
            | "doc_link"
            | "externallink"
            | "external_link"
            | "avatarurl"
            | "avatar_url"
            | "imageurl"
            | "image_url"
    ) || lower.ends_with("href")
        || lower.ends_with("url")
        || lower.ends_with("link")
        || lower.ends_with("src")
}

fn infer_sink(port_name: &str, declared_sink: Option<&str>) -> Option<String> {
    if let Some(s) = declared_sink {
        if !s.trim().is_empty() {
            return Some(s.to_string());
        }
    }
    if is_raw_html_port(port_name) {
        Some("raw_html".to_string())
    } else if is_url_like_port(port_name) {
        Some("url_href".to_string())
    } else {
        None
    }
}

fn cap_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn canonical_arg_field_name(arg: &SignalArg, idx: usize) -> String {
    if let Some(name) = &arg.name {
        return name.clone();
    }
    if let SignalArgValue::Path(p) = &arg.value {
        if let Some(leaf) = p.rsplit('.').next() {
            return leaf.to_string();
        }
    }
    format!("arg{idx}")
}

fn primary_context_of(machines: &[String]) -> String {
    machines
        .first()
        .map(|m| m.split('.').next().unwrap_or(m).to_string())
        .unwrap_or_default()
}

fn mounted_contexts(machines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for m in machines {
        let c = m.split('.').next().unwrap_or(m).to_string();
        if !c.is_empty() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn normalize_type(raw: &str) -> String {
    let t = raw.trim().trim_end_matches('?').trim().to_ascii_lowercase();
    match t.as_str() {
        "string" | "str" => "string".into(),
        "bool" | "boolean" => "bool".into(),
        "number" | "int" | "float" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32"
        | "u64" | "f32" | "f64" | "usize" | "isize" => "number".into(),
        _ => t,
    }
}

fn is_primitive_or_array_type(ty: &str) -> bool {
    let t = ty.trim().trim_end_matches('?').trim();
    if t.ends_with("[]") {
        return true;
    }
    matches!(
        t.to_ascii_lowercase().as_str(),
        "string"
            | "str"
            | "bool"
            | "boolean"
            | "number"
            | "int"
            | "float"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "f32"
            | "f64"
            | "usize"
            | "isize"
            | "void"
            | "null"
    )
}

fn lookup_type_def<'a>(
    owner_ctx: Option<&str>,
    mounted_ctxs: &[String],
    index: &'a ManifestIndex,
    type_name: &str,
) -> Option<&'a MachineTypeDef> {
    let clean = type_name.trim().trim_end_matches('?').trim();
    if let Some(oc) = owner_ctx {
        if let Some(td) = index.contexts.get(oc).and_then(|c| c.types.get(clean)) {
            return Some(td);
        }
    }
    for cn in mounted_ctxs {
        if let Some(td) = index.contexts.get(cn).and_then(|c| c.types.get(clean)) {
            return Some(td);
        }
    }
    None
}

fn resolve_enum_variants(
    owner_ctx: Option<&str>,
    mounted_ctxs: &[String],
    index: &ManifestIndex,
    ty: &str,
) -> Option<Vec<String>> {
    let clean = ty.trim().trim_end_matches('?').trim();
    if clean.contains('|') {
        let mut out = Vec::new();
        for part in clean.split('|') {
            let p = part.trim();
            if p.starts_with('"') && p.ends_with('"') && p.len() >= 2 {
                out.push(p[1..p.len() - 1].to_string());
            } else {
                return None;
            }
        }
        return if out.is_empty() { None } else { Some(out) };
    }
    match lookup_type_def(owner_ctx, mounted_ctxs, index, clean) {
        Some(MachineTypeDef::Enum(vs)) if !vs.is_empty() => Some(vs.clone()),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_struct_fields(
    owner_ctx: Option<&str>,
    mounted_ctxs: &[String],
    index: &ManifestIndex,
    start_type: &str,
    extra_segs: &[&str],
    full_path: &str,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) -> Option<String> {
    let mut cur_ty = start_type.to_string();
    for seg in extra_segs {
        let clean = cur_ty.trim().trim_end_matches('?').trim();
        if let Some(MachineTypeDef::Struct(fields)) =
            lookup_type_def(owner_ctx, mounted_ctxs, index, clean)
        {
            if let Some(next_ty) = fields.get(*seg) {
                cur_ty = next_ty.clone();
            } else {
                diags.push(ResolveDiagnostic {
                    code: "PCM-UNKNOWN-FIELD",
                    message: format!(
                        "field '{seg}' in path '{full_path}' not found on struct '{clean}'"
                    ),
                    span,
                });
                return None;
            }
        } else if is_primitive_or_array_type(clean)
            || matches!(
                lookup_type_def(owner_ctx, mounted_ctxs, index, clean),
                Some(MachineTypeDef::Enum(_))
            )
        {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-FIELD",
                message: format!(
                    "cannot traverse field '{seg}' in path '{full_path}' through non-struct type '{clean}'"
                ),
                span,
            });
            return None;
        } else {
            // Opaque/unmodeled external type: stop deep traversal cleanly.
            return None;
        }
    }
    Some(cur_ty)
}

#[derive(Debug, Clone)]
struct RowScope {
    owner_ctx: Option<String>,
    elem_type: Option<String>,
    scope_prefix: String,
}

#[derive(Debug, Clone)]
struct ResolvedSource {
    canonical_path: String,
    runtime_path: String,
    field_type: Option<String>,
    owner_ctx: Option<String>,
}

/// Validates outgoing signal payload fields & types against `in_facts` schema.
/// Shared by BOTH explicit `on sig -> fact` AND wildcard `on * -> *` bindings!
#[allow(clippy::too_many_arguments)]
fn validate_fact_payload(
    signal: &str,
    qualified_send: &str,
    fact_ctx: &str,
    finfo: &MachineFactInfo,
    provided_payload: &BTreeMap<String, (Option<String>, Option<String>)>,
    mounted_ctxs: &[String],
    index: &ManifestIndex,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) {
    for k in provided_payload.keys() {
        if !finfo.fields.contains_key(k) {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-FACT-FIELD",
                message: format!(
                    "signal '{signal}' -> fact '{qualified_send}' passes unknown payload field '{k}'"
                ),
                span,
            });
        }
    }
    for (expected_k, expected_ty) in &finfo.fields {
        let is_opt = expected_ty.trim().ends_with('?');
        match provided_payload.get(expected_k) {
            None if !is_opt => {
                diags.push(ResolveDiagnostic {
                    code: "PCM-MISSING-FACT-FIELD",
                    message: format!(
                        "signal '{signal}' -> fact '{qualified_send}' is missing required payload field '{expected_k}: {expected_ty}'"
                    ),
                    span,
                });
            }
            Some((Some(actual_ty), str_lit)) => {
                if let Some(lit) = str_lit {
                    if let Some(variants) =
                        resolve_enum_variants(Some(fact_ctx), mounted_ctxs, index, expected_ty)
                    {
                        if !variants.iter().any(|v| v == lit) {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-FACT-PAYLOAD-TYPE",
                                message: format!(
                                    "signal '{signal}' -> fact '{qualified_send}' field '{expected_k}' literal \"{lit}\" is not a valid variant of '{expected_ty}' ({variants:?})"
                                ),
                                span,
                            });
                        }
                        continue;
                    }
                }
                let norm_actual = normalize_type(actual_ty);
                let norm_expected = normalize_type(expected_ty);
                if norm_actual != "any" && norm_expected != "any" && norm_actual != norm_expected {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-FACT-PAYLOAD-TYPE",
                        message: format!(
                            "signal '{signal}' -> fact '{qualified_send}' field '{expected_k}' type mismatch: got '{actual_ty}', expected '{expected_ty}'"
                        ),
                        span,
                    });
                }
            }
            _ => {}
        }
    }
}

/// Resolves a view or row source path ONCE into its canonical qualified identity, canonical
/// runtime lookup path, and resolved type so generated code and `binding.evidence.v1` always agree!
#[allow(clippy::too_many_arguments)]
fn resolve_source_path(
    path: &str,
    primary_ctx: &str,
    mounted_ctxs: &[String],
    qualify_runtime: bool,
    row_scope: Option<&RowScope>,
    index: &ManifestIndex,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) -> ResolvedSource {
    // 1. Collection item/row path (`item.*` or `row.*`)
    if let Some(rest) = path
        .strip_prefix("row.")
        .or_else(|| path.strip_prefix("item."))
    {
        let Some(rs) = row_scope else {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-VIEW",
                message: format!(
                    "row/item path '{path}' cannot be used outside an `each` collection scope"
                ),
                span,
            });
            return ResolvedSource {
                canonical_path: path.to_string(),
                runtime_path: path.to_string(),
                field_type: None,
                owner_ctx: None,
            };
        };
        let canonical = format!("{}.{path}", rs.scope_prefix);
        let segs: Vec<&str> = rest.split('.').collect();
        let field_type = if index.has_machine_manifests {
            if let Some(ref et) = rs.elem_type {
                walk_struct_fields(
                    rs.owner_ctx.as_deref(),
                    mounted_ctxs,
                    index,
                    et,
                    &segs,
                    path,
                    span,
                    diags,
                )
            } else {
                None
            }
        } else {
            None
        };
        return ResolvedSource {
            canonical_path: canonical,
            runtime_path: path.to_string(),
            field_type,
            owner_ctx: rs.owner_ctx.clone(),
        };
    }

    // 2. Non-row view path
    if !index.has_machine_manifests {
        let canonical = if primary_ctx.is_empty() || path.split('.').next() == Some(primary_ctx) {
            path.to_string()
        } else {
            format!("{primary_ctx}.{path}")
        };
        return ResolvedSource {
            canonical_path: canonical,
            runtime_path: path.to_string(),
            field_type: None,
            owner_ctx: if primary_ctx.is_empty() {
                None
            } else {
                Some(primary_ctx.to_string())
            },
        };
    }

    let segs: Vec<&str> = path.split('.').collect();
    if segs.len() < 2 {
        diags.push(ResolveDiagnostic {
            code: "PCM-INVALID-VIEW-PATH",
            message: format!(
                "view path '{path}' must be `<view>.<field>` (or `<ctx>.<view>.<field>`)"
            ),
            span,
        });
        return ResolvedSource {
            canonical_path: path.to_string(),
            runtime_path: path.to_string(),
            field_type: None,
            owner_ctx: None,
        };
    }

    let (owner_ctx, view_name, field_segs): (&str, &str, &[&str]) = if mounted_ctxs
        .iter()
        .any(|c| c == segs[0])
    {
        if segs.len() < 3 {
            diags.push(ResolveDiagnostic {
                code: "PCM-INVALID-VIEW-PATH",
                message: format!("context-qualified path '{path}' must be `<ctx>.<view>.<field>`"),
                span,
            });
            return ResolvedSource {
                canonical_path: path.to_string(),
                runtime_path: path.to_string(),
                field_type: None,
                owner_ctx: Some(segs[0].to_string()),
            };
        }
        (segs[0], segs[1], &segs[2..])
    } else {
        let matching_ctxs: Vec<&str> = mounted_ctxs
            .iter()
            .filter(|cn| {
                index
                    .contexts
                    .get(*cn)
                    .map(|c| c.views.contains_key(segs[0]))
                    .unwrap_or(false)
            })
            .map(String::as_str)
            .collect();
        match matching_ctxs.as_slice() {
            [] => {
                diags.push(ResolveDiagnostic {
                    code: "PCM-UNKNOWN-VIEW",
                    message: format!(
                        "view '{}' in path '{path}' not found in mounted contexts {:?}",
                        segs[0], mounted_ctxs
                    ),
                    span,
                });
                return ResolvedSource {
                    canonical_path: path.to_string(),
                    runtime_path: path.to_string(),
                    field_type: None,
                    owner_ctx: None,
                };
            }
            [single] => (*single, segs[0], &segs[1..]),
            many => {
                diags.push(ResolveDiagnostic {
                        code: "PCM-AMBIGUOUS-VIEW",
                        message: format!(
                            "view '{}' in path '{path}' is declared on multiple mounted contexts {:?}; qualify as `<ctx>.{path}`",
                            segs[0], many
                        ),
                        span,
                    });
                return ResolvedSource {
                    canonical_path: path.to_string(),
                    runtime_path: path.to_string(),
                    field_type: None,
                    owner_ctx: None,
                };
            }
        }
    };

    let tail = field_segs.join(".");
    let canonical = format!("{owner_ctx}.{view_name}.{tail}");
    // Single-context runtimes pass `{ ui: ... }` directly; multi-context subtrees key by context!
    let runtime_path = if qualify_runtime {
        canonical.clone()
    } else {
        format!("{view_name}.{tail}")
    };
    let mut field_type = None;
    if let Some(mc) = index.contexts.get(owner_ctx) {
        let Some(vinfo) = mc.views.get(view_name) else {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-VIEW",
                message: format!("view '{view_name}' not found on context '{owner_ctx}'"),
                span,
            });
            return ResolvedSource {
                canonical_path: canonical,
                runtime_path,
                field_type: None,
                owner_ctx: Some(owner_ctx.to_string()),
            };
        };
        let first_field = field_segs[0];
        if !vinfo.fields.is_empty() {
            let Some(ft) = vinfo.fields.get(first_field) else {
                diags.push(ResolveDiagnostic {
                    code: "PCM-UNKNOWN-FIELD",
                    message: format!(
                        "field '{first_field}' not found on view '{owner_ctx}.{view_name}'"
                    ),
                    span,
                });
                return ResolvedSource {
                    canonical_path: canonical,
                    runtime_path,
                    field_type: None,
                    owner_ctx: Some(owner_ctx.to_string()),
                };
            };
            field_type = walk_struct_fields(
                Some(owner_ctx),
                mounted_ctxs,
                index,
                ft,
                &field_segs[1..],
                path,
                span,
                diags,
            );
        }
    }

    ResolvedSource {
        canonical_path: canonical,
        runtime_path,
        field_type,
        owner_ctx: Some(owner_ctx.to_string()),
    }
}

/// Validates target machine declarations (`to <ctx>.<machine>`) against `machine.manifest.v1`.
fn validate_machines(
    machines: &[String],
    index: &ManifestIndex,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) {
    let mut seen_ctxs = BTreeSet::new();
    for mp in machines {
        let segs: Vec<&str> = mp.split('.').collect();
        if segs.len() != 2 || segs[0].is_empty() || segs[1].is_empty() {
            diags.push(ResolveDiagnostic {
                code: "PCM-INVALID-MACHINE",
                message: format!(
                    "machine target '{mp}' must have exact `<context>.<machine>` shape"
                ),
                span,
            });
            continue;
        }
        let cn = segs[0];
        let mn = segs[1];
        if !seen_ctxs.insert(cn.to_string()) {
            diags.push(ResolveDiagnostic {
                code: "PCM-DUPLICATE-CONTEXT",
                message: format!("context '{cn}' mounted more than once in the same mount block"),
                span,
            });
            continue;
        }
        if !index.has_machine_manifests {
            continue;
        }
        let Some(mc) = index.contexts.get(cn) else {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-MACHINE",
                message: format!("context '{cn}' (from '{mp}') not found in machine.manifest.v1"),
                span,
            });
            continue;
        };
        if !mc.machines.is_empty() && !mc.machines.contains(mn) {
            diags.push(ResolveDiagnostic {
                code: "PCM-UNKNOWN-MACHINE",
                message: format!("machine '{mp}' not found in context '{cn}'"),
                span,
            });
        }
    }
}

enum FactLookup<'a> {
    Found(String, String, &'a MachineFactInfo),
    NotFound,
    Ambiguous(Vec<String>),
}

fn lookup_fact<'a>(
    send: &str,
    mounted_ctxs: &[String],
    index: &'a ManifestIndex,
) -> FactLookup<'a> {
    if send.contains('.') {
        let segs: Vec<&str> = send.split('.').collect();
        if segs.len() != 2 {
            return FactLookup::NotFound;
        }
        let (ctx_part, fact_part) = (segs[0], segs[1]);
        if mounted_ctxs.iter().any(|c| c == ctx_part) {
            if let Some(f) = index
                .contexts
                .get(ctx_part)
                .and_then(|c| c.in_facts.get(fact_part))
            {
                return FactLookup::Found(ctx_part.to_string(), fact_part.to_string(), f);
            }
        }
        return FactLookup::NotFound;
    }
    let mut matches = Vec::new();
    for cn in mounted_ctxs {
        if let Some(f) = index.contexts.get(cn).and_then(|c| c.in_facts.get(send)) {
            matches.push((cn.clone(), f));
        }
    }
    match matches.len() {
        0 => FactLookup::NotFound,
        1 => {
            let (cn, f) = matches.remove(0);
            FactLookup::Found(cn, send.to_string(), f)
        }
        _ => FactLookup::Ambiguous(matches.into_iter().map(|(c, _)| c).collect()),
    }
}

/// Reserves a generated JS/React prop key in the unified collision map.
/// Allows ONLY `"prop"` <-> `"auto_disabled"` merging (which codegen OR-merges cleanly!).
fn reserve_generated_key(
    generated_keys: &mut BTreeMap<String, &'static str>,
    key: &str,
    kind: &'static str,
    component: &str,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) -> bool {
    match generated_keys.get(key).copied() {
        None => {
            generated_keys.insert(key.to_string(), kind);
            true
        }
        Some(existing)
            if (existing == "prop" && kind == "auto_disabled")
                || (existing == "auto_disabled" && kind == "prop") =>
        {
            // Explicit `<signal>Disabled` prop merges cleanly with automatic machine gate!
            generated_keys.insert(key.to_string(), "prop");
            true
        }
        Some(existing) => {
            diags.push(ResolveDiagnostic {
                code: "PCM-PORT-COLLISION",
                message: format!(
                    "generated key '{key}' ({kind}) collides with existing {existing} key on '{component}'"
                ),
                span,
            });
            false
        }
    }
}

fn validate_slot_port(
    comp_info: Option<&UiComponentInfo>,
    component: &str,
    slot: &str,
    span: Span,
    diags: &mut Vec<ResolveDiagnostic>,
) {
    if let Some(cinfo) = comp_info {
        match cinfo.ports.get(slot) {
            Some(p) if p.kind == "slot" => {}
            Some(p) => {
                diags.push(ResolveDiagnostic {
                    code: "PCM-WRONG-PORT-KIND",
                    message: format!(
                        "port '{slot}' on '{component}' is '{}', expected 'slot'",
                        p.kind
                    ),
                    span,
                });
            }
            None => {
                diags.push(ResolveDiagnostic {
                    code: "PCM-UNKNOWN-SLOT",
                    message: format!("slot '{slot}' not declared on component '{component}'"),
                    span,
                });
            }
        }
    }
}

fn collect_subtree_contexts(m: &MountDecl, out: &mut BTreeSet<String>) {
    for spec in &m.machines {
        let ctx = spec.split('.').next().unwrap_or(spec);
        if !ctx.is_empty() {
            out.insert(ctx.to_string());
        }
    }
    collect_items_contexts(&m.items, out);
}

fn collect_items_contexts(items: &[MountItem], out: &mut BTreeSet<String>) {
    for item in items {
        match item {
            MountItem::WhenMount { mount, .. } => collect_subtree_contexts(mount, out),
            MountItem::EachBlock { body, .. } => match body {
                EachBody::Inline { items, .. } => collect_items_contexts(items, out),
                EachBody::Match { arms, .. } => {
                    for arm in arms {
                        collect_items_contexts(&arm.items, out);
                    }
                }
            },
            _ => {}
        }
    }
}

pub fn resolve_pcm(
    pcm: &PcmFile,
    index: &ManifestIndex,
) -> Result<Vec<ResolvedMount>, Vec<ResolveDiagnostic>> {
    let mut diags = Vec::new();
    let mut out = Vec::new();
    let mut seen_root_components = BTreeSet::new();
    for m in &pcm.mounts {
        if !seen_root_components.insert(m.component.clone()) {
            diags.push(ResolveDiagnostic {
                code: "PCM-DUPLICATE-MOUNT",
                message: format!(
                    "duplicate top-level mount for component '{}' (each root component may be mounted once per .pcm file)",
                    m.component
                ),
                span: m.span,
            });
            continue;
        }
        let primary_ctx = primary_context_of(&m.machines);
        let mut all_ctxs = BTreeSet::new();
        collect_subtree_contexts(m, &mut all_ctxs);
        let qualify_runtime = all_ctxs.len() > 1;
        let rm = resolve_mount(
            m,
            &primary_ctx,
            &m.machines,
            qualify_runtime,
            None,
            &m.component,
            index,
            &mut diags,
        );
        out.push(rm);
    }
    if diags.is_empty() {
        Ok(out)
    } else {
        Err(diags)
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_mount(
    m: &MountDecl,
    primary_ctx: &str,
    inherited_machines: &[String],
    qualify_runtime: bool,
    row_scope: Option<&RowScope>,
    instance_path: &str,
    index: &ManifestIndex,
    diags: &mut Vec<ResolveDiagnostic>,
) -> ResolvedMount {
    let eff_machines = if m.machines.is_empty() {
        inherited_machines.to_vec()
    } else {
        m.machines.clone()
    };
    let eff_ctx = if m.machines.is_empty() {
        primary_ctx.to_string()
    } else {
        primary_context_of(&m.machines)
    };
    if !m.machines.is_empty() {
        validate_machines(&m.machines, index, m.span, diags);
    }

    let comp_info = index.components.get(&m.component);
    if index.has_ui_manifests && comp_info.is_none() {
        diags.push(ResolveDiagnostic {
            code: "PCM-UNKNOWN-COMPONENT",
            message: format!("component '{}' not found in ui.manifest.v1", m.component),
            span: m.span,
        });
    }

    let mut mounted_instances = vec![MountedInstanceEvidence {
        instance: instance_path.to_string(),
        component: m.component.clone(),
    }];
    let mut edges = Vec::new();
    let mut expanded_wildcards = Vec::new();
    let resolved = resolve_items(
        &m.component,
        instance_path,
        comp_info,
        &eff_ctx,
        &eff_machines,
        qualify_runtime,
        row_scope,
        &m.items,
        index,
        &mut mounted_instances,
        &mut edges,
        &mut expanded_wildcards,
        diags,
    );

    ResolvedMount {
        component: m.component.clone(),
        machines: eff_machines,
        primary_context: eff_ctx,
        at_slot: m.at_slot.clone(),
        props: resolved.props,
        signals: resolved.signals,
        sub_mounts: resolved.sub_mounts,
        when_mounts: resolved.when_mounts,
        match_mounts: resolved.match_mounts,
        each_blocks: resolved.each_blocks,
        extern_slots: resolved.extern_slots,
        mounted_instances,
        edges,
        expanded_wildcards,
        manifest_verified: index.has_ui_manifests && index.has_machine_manifests,
    }
}

struct ResolvedItems {
    props: Vec<ResolvedPropBind>,
    signals: Vec<ResolvedSignalBind>,
    sub_mounts: Vec<ResolvedMount>,
    when_mounts: Vec<ResolvedWhenMount>,
    match_mounts: Vec<ResolvedMatchMount>,
    each_blocks: Vec<ResolvedEach>,
    extern_slots: Vec<ResolvedExternSlot>,
}

#[allow(clippy::too_many_arguments)]
fn resolve_items(
    component: &str,
    instance_path: &str,
    comp_info: Option<&UiComponentInfo>,
    primary_ctx: &str,
    eff_machines: &[String],
    qualify_runtime: bool,
    row_scope: Option<&RowScope>,
    items: &[MountItem],
    index: &ManifestIndex,
    mounted_instances: &mut Vec<MountedInstanceEvidence>,
    edges: &mut Vec<ResolvedEdge>,
    expanded_wildcards: &mut Vec<String>,
    diags: &mut Vec<ResolveDiagnostic>,
) -> ResolvedItems {
    let mut props = Vec::new();
    let mut signals = Vec::new();
    let mut sub_mounts = Vec::new();
    let mut when_mounts = Vec::new();
    let mut match_mounts = Vec::new();
    let mut each_blocks = Vec::new();
    let mut extern_slots = Vec::new();

    let mounted_ctxs = mounted_contexts(eff_machines);

    let mut explicit_props = BTreeSet::new();
    let mut explicit_signals = BTreeSet::new();
    let mut bound_props = BTreeSet::new();
    let mut bound_signals = BTreeSet::new();
    let mut bound_slots = BTreeSet::new();
    let mut generated_keys: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut seen_bind_wildcards = BTreeSet::new();
    let mut saw_signal_wildcard = false;

    for item in items {
        match item {
            MountItem::PropBind { prop, span, .. } => {
                if !explicit_props.insert(prop.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-DUPLICATE-PROP",
                        message: format!(
                            "duplicate explicit prop binding '{prop}' on '{component}'"
                        ),
                        span: *span,
                    });
                }
            }
            MountItem::SignalBind { signal, span, .. } => {
                if !explicit_signals.insert(signal.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-DUPLICATE-SIGNAL",
                        message: format!("duplicate signal handler 'on {signal}' on '{component}'"),
                        span: *span,
                    });
                }
            }
            _ => {}
        }
    }

    for item in items {
        match item {
            MountItem::PropBind {
                prop,
                from,
                transforms,
                span,
            } => {
                if !bound_props.insert(prop.clone()) {
                    continue;
                }
                reserve_generated_key(&mut generated_keys, prop, "prop", component, *span, diags);
                let port_info = comp_info.and_then(|c| c.ports.get(prop));
                if let Some(cinfo) = comp_info {
                    if !cinfo.has_prop_or_synthetic_disabled(prop) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-UNKNOWN-PORT",
                            message: format!(
                                "prop '{prop}' not declared on component '{component}'"
                            ),
                            span: *span,
                        });
                    }
                }
                let src = resolve_source_path(
                    from,
                    primary_ctx,
                    &mounted_ctxs,
                    qualify_runtime,
                    row_scope,
                    index,
                    *span,
                    diags,
                );
                let sink = infer_sink(prop, port_info.and_then(|p| p.sink.as_deref()));
                let extern_adapter = port_info
                    .and_then(|p| p.extern_adapter.clone())
                    .or_else(|| comp_info.and_then(|c| c.extern_adapter.clone()));
                props.push(ResolvedPropBind {
                    prop: prop.clone(),
                    from: src.runtime_path,
                    transforms: transforms.clone(),
                    wildcard: false,
                    is_url_sink: sink.as_deref() == Some("url_href"),
                    value_type: if transforms.is_empty() {
                        src.field_type
                    } else {
                        None
                    },
                });
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: src.canonical_path,
                    to: format!("{component}.{prop}"),
                    kind: "prop".into(),
                    transforms: transforms.clone(),
                    extern_adapter,
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink,
                });
            }
            MountItem::WildcardBind { prefix, span } => {
                if !seen_bind_wildcards.insert(prefix.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-DUPLICATE-WILDCARD",
                        message: format!("duplicate wildcard `bind {prefix}.*` on '{component}'"),
                        span: *span,
                    });
                    continue;
                }
                let Some(cinfo) = comp_info else {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-UNRESOLVED",
                        message: format!(
                            "`bind {prefix}.*` requires component '{component}' in ui.manifest.v1"
                        ),
                        span: *span,
                    });
                    continue;
                };
                let prefix_segs: Vec<&str> = prefix.split('.').collect();
                let resolved_view: Option<(&str, &str, &MachineViewInfo)> = match prefix_segs
                    .as_slice()
                {
                    [ctx_part, view_part] => {
                        if !mounted_ctxs.iter().any(|c| c == ctx_part) {
                            diags.push(ResolveDiagnostic {
                                    code: "PCM-UNKNOWN-MACHINE",
                                    message: format!(
                                        "`bind {prefix}.*` references context '{ctx_part}' not mounted on '{component}' (mounted: {:?})",
                                        mounted_ctxs
                                    ),
                                    span: *span,
                                });
                            continue;
                        }
                        index
                            .contexts
                            .get(*ctx_part)
                            .and_then(|c| c.views.get(*view_part))
                            .map(|v| (*ctx_part, *view_part, v))
                    }
                    [view_part] => {
                        let matches: Vec<(&str, &MachineViewInfo)> = mounted_ctxs
                            .iter()
                            .filter_map(|cn| {
                                index
                                    .contexts
                                    .get(cn)
                                    .and_then(|c| c.views.get(*view_part))
                                    .map(|v| (cn.as_str(), v))
                            })
                            .collect();
                        match matches.as_slice() {
                            [] => None,
                            [(cn, v)] => Some((*cn, *view_part, *v)),
                            many => {
                                let cns: Vec<&str> = many.iter().map(|(c, _)| *c).collect();
                                diags.push(ResolveDiagnostic {
                                        code: "PCM-AMBIGUOUS-VIEW",
                                        message: format!(
                                            "`bind {prefix}.*` matches view '{view_part}' in multiple contexts {:?}; qualify as `bind <ctx>.{view_part}.*`",
                                            cns
                                        ),
                                        span: *span,
                                    });
                                continue;
                            }
                        }
                    }
                    _ => {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-WILDCARD-UNRESOLVED",
                            message: format!(
                                "`bind {prefix}.*` must target `<view>.*` or `<ctx>.<view>.*`"
                            ),
                            span: *span,
                        });
                        continue;
                    }
                };
                let Some((resolved_ctx, view_name, vinfo)) = resolved_view else {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-UNRESOLVED",
                        message: format!(
                            "`bind {prefix}.*` view not found on mounted contexts {:?}",
                            mounted_ctxs
                        ),
                        span: *span,
                    });
                    continue;
                };
                let pattern = format!("bind {prefix}.*");
                let mut matched_any = false;
                for (pname, pinfo) in &cinfo.ports {
                    if pinfo.kind != "prop" || explicit_props.contains(pname) {
                        continue;
                    }
                    if vinfo.fields.contains_key(pname) {
                        if !bound_props.insert(pname.clone()) {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-DUPLICATE-WILDCARD",
                                message: format!(
                                    "overlapping wildcard `bind {prefix}.*` collides on prop '{pname}' of '{component}'"
                                ),
                                span: *span,
                            });
                            continue;
                        }
                        if !reserve_generated_key(
                            &mut generated_keys,
                            pname,
                            "prop",
                            component,
                            *span,
                            diags,
                        ) {
                            continue;
                        }
                        matched_any = true;
                        let canonical_from = format!("{resolved_ctx}.{view_name}.{pname}");
                        let runtime_from = if qualify_runtime {
                            canonical_from.clone()
                        } else {
                            format!("{view_name}.{pname}")
                        };
                        let sink = infer_sink(pname, pinfo.sink.as_deref());
                        let extern_adapter = pinfo
                            .extern_adapter
                            .clone()
                            .or_else(|| cinfo.extern_adapter.clone());
                        props.push(ResolvedPropBind {
                            prop: pname.clone(),
                            from: runtime_from,
                            transforms: Vec::new(),
                            wildcard: true,
                            is_url_sink: sink.as_deref() == Some("url_href"),
                            value_type: vinfo.fields.get(pname).cloned(),
                        });
                        expanded_wildcards.push(format!(
                            "{pattern} => {component}.{pname} <- {canonical_from}"
                        ));
                        edges.push(ResolvedEdge {
                            instance: instance_path.to_string(),
                            from: canonical_from,
                            to: format!("{component}.{pname}"),
                            kind: "prop".into(),
                            transforms: Vec::new(),
                            extern_adapter,
                            wildcard: true,
                            wildcard_pattern: Some(pattern.clone()),
                            privileged: false,
                            sink,
                        });
                    }
                }
                if !matched_any {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-EMPTY",
                        message: format!(
                            "`bind {prefix}.*` matched 0 unbound props on '{component}'"
                        ),
                        span: *span,
                    });
                }
            }
            MountItem::SignalBind {
                signal,
                send,
                args,
                auto_disable,
                span,
            } => {
                if !bound_signals.insert(signal.clone()) {
                    continue;
                }
                let handler_key = format!("on{}", cap_first(signal));
                reserve_generated_key(
                    &mut generated_keys,
                    &handler_key,
                    "handler",
                    component,
                    *span,
                    diags,
                );
                if *auto_disable {
                    let disabled_key = format!("{signal}Disabled");
                    reserve_generated_key(
                        &mut generated_keys,
                        &disabled_key,
                        "auto_disabled",
                        component,
                        *span,
                        diags,
                    );
                }
                let port_info = comp_info.and_then(|c| c.ports.get(signal));
                if let Some(cinfo) = comp_info {
                    match cinfo.ports.get(signal) {
                        Some(p) if p.kind == "signal" => {}
                        Some(p) => {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-WRONG-PORT-KIND",
                                message: format!(
                                    "port '{signal}' on '{component}' is '{}', expected 'signal'",
                                    p.kind
                                ),
                                span: *span,
                            });
                        }
                        None => {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-UNKNOWN-SIGNAL",
                                message: format!(
                                    "signal '{signal}' not declared on component '{component}'"
                                ),
                                span: *span,
                            });
                        }
                    }
                }
                let (fact_ctx, fact_name_canonical, fact_info_opt) = if index.has_machine_manifests
                {
                    match lookup_fact(send, &mounted_ctxs, index) {
                        FactLookup::Found(fc, fnm, fi) => (fc, fnm, Some(fi)),
                        FactLookup::Ambiguous(ctxs) => {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-AMBIGUOUS-FACT",
                                message: format!(
                                    "fact '{send}' is declared in multiple mounted contexts {:?}; qualify as `<ctx>.{send}`",
                                    ctxs
                                ),
                                span: *span,
                            });
                            (primary_ctx.to_string(), send.clone(), None)
                        }
                        FactLookup::NotFound => {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-UNKNOWN-FACT",
                                message: format!(
                                    "fact '{send}' not declared in mounted contexts {:?}",
                                    mounted_ctxs
                                ),
                                span: *span,
                            });
                            (primary_ctx.to_string(), send.clone(), None)
                        }
                    }
                } else {
                    (primary_ctx.to_string(), send.clone(), None)
                };
                let privileged = fact_info_opt.map(|f| f.privileged).unwrap_or(false);
                let qualified_send = if fact_ctx.is_empty() || fact_name_canonical.contains('.') {
                    fact_name_canonical.clone()
                } else {
                    format!("{fact_ctx}.{fact_name_canonical}")
                };

                let signal_params = port_info.map(|p| p.params.clone()).unwrap_or_default();
                let mut payload_fields = Vec::new();
                let mut seen_payload_keys = BTreeSet::new();
                // key -> (optional inferred type, optional string literal value)
                let mut provided_payload: BTreeMap<String, (Option<String>, Option<String>)> =
                    BTreeMap::new();

                for (idx, a) in args.iter().enumerate() {
                    let field_key = canonical_arg_field_name(a, idx);
                    if !seen_payload_keys.insert(field_key.clone()) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-DUPLICATE-SIGNAL-PAYLOAD",
                            message: format!(
                                "duplicate payload field '{field_key}' in `on {signal} -> {send}`"
                            ),
                            span: a.span,
                        });
                        continue;
                    }
                    let val = match &a.value {
                        SignalArgValue::Path(p) => {
                            let src = resolve_source_path(
                                p,
                                primary_ctx,
                                &mounted_ctxs,
                                qualify_runtime,
                                row_scope,
                                index,
                                a.span,
                                diags,
                            );
                            provided_payload.insert(field_key.clone(), (src.field_type, None));
                            edges.push(ResolvedEdge {
                                instance: instance_path.to_string(),
                                from: src.canonical_path,
                                to: format!("{qualified_send}.{field_key}"),
                                kind: "signal_arg".into(),
                                transforms: Vec::new(),
                                extern_adapter: None,
                                wildcard: false,
                                wildcard_pattern: None,
                                privileged,
                                sink: None,
                            });
                            ResolvedPayloadValue::Path(src.runtime_path)
                        }
                        SignalArgValue::StringLit(s) => {
                            provided_payload.insert(
                                field_key.clone(),
                                (Some("string".into()), Some(s.clone())),
                            );
                            ResolvedPayloadValue::StringLit(s.clone())
                        }
                        SignalArgValue::BoolLit(b) => {
                            provided_payload.insert(field_key.clone(), (Some("bool".into()), None));
                            ResolvedPayloadValue::BoolLit(*b)
                        }
                        SignalArgValue::IntLit(n) => {
                            provided_payload
                                .insert(field_key.clone(), (Some("number".into()), None));
                            ResolvedPayloadValue::IntLit(*n)
                        }
                    };
                    payload_fields.push(ResolvedPayloadField {
                        key: field_key,
                        value: val,
                    });
                }
                for p in &signal_params {
                    if !seen_payload_keys.insert(p.clone()) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-DUPLICATE-SIGNAL-PAYLOAD",
                            message: format!(
                                "signal parameter '{p}' collides with explicit argument '{p}' in `on {signal} -> {send}`"
                            ),
                            span: *span,
                        });
                        continue;
                    }
                    let pty = port_info.and_then(|pi| pi.param_types.get(p).cloned());
                    provided_payload.insert(p.clone(), (pty, None));
                    payload_fields.push(ResolvedPayloadField {
                        key: p.clone(),
                        value: ResolvedPayloadValue::SignalParam(p.clone()),
                    });
                }

                // Validate outgoing signal payload fields & types against `in_facts` schema!
                if let Some(finfo) = fact_info_opt {
                    validate_fact_payload(
                        signal,
                        &qualified_send,
                        &fact_ctx,
                        finfo,
                        &provided_payload,
                        &mounted_ctxs,
                        index,
                        *span,
                        diags,
                    );
                    // Fill omitted nullable (`T?`) fields with explicit `null` to match
                    // Tinkertank's `{ readonly field: T | null }` runtime payload contract.
                    for (expected_k, expected_ty) in &finfo.fields {
                        if expected_ty.trim().ends_with('?') && !seen_payload_keys.contains(expected_k) {
                            payload_fields.push(ResolvedPayloadField {
                                key: expected_k.clone(),
                                value: ResolvedPayloadValue::NullLit,
                            });
                        }
                    }
                }

                let runtime_send = if qualify_runtime && !fact_ctx.is_empty() {
                    qualified_send.clone()
                } else {
                    send.clone()
                };
                signals.push(ResolvedSignalBind {
                    signal: signal.clone(),
                    send: runtime_send,
                    owner_ctx: fact_ctx.clone(),
                    fact_name: fact_name_canonical.clone(),
                    fact_fields: fact_info_opt
                        .map(|f| f.fields.clone())
                        .unwrap_or_default(),
                    payload_fields,
                    signal_params,
                    auto_disable: *auto_disable,
                    wildcard: false,
                });
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: format!("{component}.{signal}"),
                    to: qualified_send,
                    kind: "signal".into(),
                    transforms: Vec::new(),
                    extern_adapter: comp_info.and_then(|c| c.extern_adapter.clone()),
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged,
                    sink: None,
                });
            }
            MountItem::WildcardSignal { span } => {
                if saw_signal_wildcard {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-DUPLICATE-WILDCARD",
                        message: format!("duplicate `on * -> *` wildcard on '{component}'"),
                        span: *span,
                    });
                    continue;
                }
                saw_signal_wildcard = true;
                let Some(cinfo) = comp_info else {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-UNRESOLVED",
                        message: format!(
                            "`on * -> *` requires component '{component}' in ui.manifest.v1"
                        ),
                        span: *span,
                    });
                    continue;
                };
                if !index.has_machine_manifests {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-UNRESOLVED",
                        message: format!(
                            "`on * -> *` requires machine.manifest.v1 for contexts {:?}",
                            mounted_ctxs
                        ),
                        span: *span,
                    });
                    continue;
                }
                let mut matched_any = false;
                for (sname, pinfo) in &cinfo.ports {
                    if pinfo.kind != "signal" || explicit_signals.contains(sname) {
                        continue;
                    }
                    if let FactLookup::Found(fact_ctx, fact_name, finfo) =
                        lookup_fact(sname, &mounted_ctxs, index)
                    {
                        if !bound_signals.insert(sname.clone()) {
                            continue;
                        }
                        let handler_key = format!("on{}", cap_first(sname));
                        if !reserve_generated_key(
                            &mut generated_keys,
                            &handler_key,
                            "handler",
                            component,
                            *span,
                            diags,
                        ) {
                            continue;
                        }
                        let disabled_key = format!("{sname}Disabled");
                        if !reserve_generated_key(
                            &mut generated_keys,
                            &disabled_key,
                            "auto_disabled",
                            component,
                            *span,
                            diags,
                        ) {
                            continue;
                        }
                        matched_any = true;
                        let qualified_send = format!("{fact_ctx}.{fact_name}");
                        let mut wc_provided: BTreeMap<String, (Option<String>, Option<String>)> =
                            BTreeMap::new();
                        for p in &pinfo.params {
                            wc_provided
                                .insert(p.clone(), (pinfo.param_types.get(p).cloned(), None));
                        }
                        validate_fact_payload(
                            sname,
                            &qualified_send,
                            &fact_ctx,
                            finfo,
                            &wc_provided,
                            &mounted_ctxs,
                            index,
                            *span,
                            diags,
                        );
                        let mut payload_fields: Vec<ResolvedPayloadField> = pinfo
                            .params
                            .iter()
                            .map(|p| ResolvedPayloadField {
                                key: p.clone(),
                                value: ResolvedPayloadValue::SignalParam(p.clone()),
                            })
                            .collect();
                        for (expected_k, expected_ty) in &finfo.fields {
                            if expected_ty.trim().ends_with('?') && !wc_provided.contains_key(expected_k) {
                                payload_fields.push(ResolvedPayloadField {
                                    key: expected_k.clone(),
                                    value: ResolvedPayloadValue::NullLit,
                                });
                            }
                        }
                        let runtime_send = if qualify_runtime && !fact_ctx.is_empty() {
                            qualified_send.clone()
                        } else {
                            sname.clone()
                        };
                        signals.push(ResolvedSignalBind {
                            signal: sname.clone(),
                            send: runtime_send,
                            owner_ctx: fact_ctx.clone(),
                            fact_name: fact_name.clone(),
                            fact_fields: finfo.fields.clone(),
                            payload_fields,
                            signal_params: pinfo.params.clone(),
                            auto_disable: true,
                            wildcard: true,
                        });
                        expanded_wildcards.push(format!(
                            "on * -> * => {component}.{sname} -> {qualified_send}"
                        ));
                        edges.push(ResolvedEdge {
                            instance: instance_path.to_string(),
                            from: format!("{component}.{sname}"),
                            to: qualified_send,
                            kind: "signal".into(),
                            transforms: Vec::new(),
                            extern_adapter: pinfo
                                .extern_adapter
                                .clone()
                                .or_else(|| cinfo.extern_adapter.clone()),
                            wildcard: true,
                            wildcard_pattern: Some("on * -> *".into()),
                            privileged: finfo.privileged,
                            sink: None,
                        });
                    }
                }
                if !matched_any {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-WILDCARD-EMPTY",
                        message: format!("`on * -> *` matched 0 unbound signals on '{component}'"),
                        span: *span,
                    });
                }
            }
            MountItem::SubMount { mount, span } => {
                let slot_name = mount.at_slot.as_deref().unwrap_or(&mount.component);
                validate_slot_port(comp_info, component, slot_name, *span, diags);
                if !bound_slots.insert(slot_name.to_string()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-PORT-COLLISION",
                        message: format!(
                            "slot '{slot_name}' bound more than once on '{component}'"
                        ),
                        span: *span,
                    });
                } else {
                    reserve_generated_key(
                        &mut generated_keys,
                        slot_name,
                        "slot",
                        component,
                        *span,
                        diags,
                    );
                }
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: format!("{primary_ctx}.slot:{slot_name}"),
                    to: format!("{component}.{slot_name}"),
                    kind: "slot".into(),
                    transforms: Vec::new(),
                    extern_adapter: None,
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink: None,
                });
                let child_instance =
                    format!("{instance_path}.mount[{slot_name}].{}", mount.component);
                let sub = resolve_mount(
                    mount,
                    primary_ctx,
                    eff_machines,
                    qualify_runtime,
                    row_scope,
                    &child_instance,
                    index,
                    diags,
                );
                mounted_instances.extend(sub.mounted_instances.clone());
                edges.extend(sub.edges.clone());
                expanded_wildcards.extend(sub.expanded_wildcards.clone());
                sub_mounts.push(sub);
            }
            MountItem::WhenMount { cond, mount, span } => {
                let clean_cond = cond.trim_start_matches('!');
                let cond_src = resolve_source_path(
                    clean_cond,
                    primary_ctx,
                    &mounted_ctxs,
                    qualify_runtime,
                    row_scope,
                    index,
                    *span,
                    diags,
                );
                let slot_name = mount.at_slot.as_deref().unwrap_or(&mount.component);
                validate_slot_port(comp_info, component, slot_name, *span, diags);
                if !bound_slots.insert(slot_name.to_string()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-PORT-COLLISION",
                        message: format!(
                            "slot '{slot_name}' bound more than once on '{component}'"
                        ),
                        span: *span,
                    });
                } else {
                    reserve_generated_key(
                        &mut generated_keys,
                        slot_name,
                        "slot",
                        component,
                        *span,
                        diags,
                    );
                }
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: cond_src.canonical_path,
                    to: format!("{component}.{slot_name}"),
                    kind: "slot".into(),
                    transforms: Vec::new(),
                    extern_adapter: None,
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink: None,
                });
                let child_instance =
                    format!("{instance_path}.when[{slot_name}].{}", mount.component);
                let sub = resolve_mount(
                    mount,
                    primary_ctx,
                    eff_machines,
                    qualify_runtime,
                    row_scope,
                    &child_instance,
                    index,
                    diags,
                );
                mounted_instances.extend(sub.mounted_instances.clone());
                edges.extend(sub.edges.clone());
                expanded_wildcards.extend(sub.expanded_wildcards.clone());
                let resolved_cond = if cond.starts_with('!') {
                    format!("!{}", cond_src.runtime_path)
                } else {
                    cond_src.runtime_path
                };
                when_mounts.push(ResolvedWhenMount {
                    cond: resolved_cond,
                    mount: sub,
                });
            }
            MountItem::MatchMount {
                discriminant,
                slot,
                arms,
                span,
            } => {
                validate_slot_port(comp_info, component, slot, *span, diags);
                if !bound_slots.insert(slot.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-PORT-COLLISION",
                        message: format!("slot '{slot}' bound more than once on '{component}'"),
                        span: *span,
                    });
                } else {
                    reserve_generated_key(
                        &mut generated_keys,
                        slot,
                        "slot",
                        component,
                        *span,
                        diags,
                    );
                }
                let disc_src = resolve_source_path(
                    discriminant,
                    primary_ctx,
                    &mounted_ctxs,
                    qualify_runtime,
                    row_scope,
                    index,
                    *span,
                    diags,
                );
                let valid_variants = disc_src.field_type.as_deref().and_then(|ft| {
                    resolve_enum_variants(
                        disc_src.owner_ctx.as_deref(),
                        &mounted_ctxs,
                        index,
                        ft,
                    )
                });
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: disc_src.canonical_path,
                    to: format!("{component}.{slot}"),
                    kind: "slot".into(),
                    transforms: Vec::new(),
                    extern_adapter: None,
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink: None,
                });
                let mut seen_variants = BTreeSet::new();
                let mut rarms = Vec::new();
                for arm in arms {
                    if !seen_variants.insert(arm.variant.clone()) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-DUPLICATE-VARIANT",
                            message: format!(
                                "duplicate match variant '{}' in `match {discriminant} at {slot}`",
                                arm.variant
                            ),
                            span: arm.span,
                        });
                        continue;
                    }
                    if let Some(ref vv) = valid_variants {
                        if !vv.iter().any(|v| v == &arm.variant) {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-UNKNOWN-VARIANT",
                                message: format!(
                                    "match variant '{}' is not a valid variant for `{discriminant}` (available: {:?})",
                                    arm.variant, vv
                                ),
                                span: arm.span,
                            });
                        }
                    }
                    let arm_inst = format!(
                        "{instance_path}.match[{slot}][{}].{}",
                        arm.variant, arm.mount.component
                    );
                    let sub = resolve_mount(
                        &arm.mount,
                        primary_ctx,
                        eff_machines,
                        qualify_runtime,
                        row_scope,
                        &arm_inst,
                        index,
                        diags,
                    );
                    mounted_instances.extend(sub.mounted_instances.clone());
                    edges.extend(sub.edges.clone());
                    expanded_wildcards.extend(sub.expanded_wildcards.clone());
                    rarms.push(ResolvedMatchMountArm {
                        variant: arm.variant.clone(),
                        mount: sub,
                    });
                }
                match_mounts.push(ResolvedMatchMount {
                    discriminant: disc_src.runtime_path,
                    slot: slot.clone(),
                    arms: rarms,
                });
            }
            MountItem::EachBlock {
                slot,
                from,
                key,
                body,
                span,
            } => {
                validate_slot_port(comp_info, component, slot, *span, diags);
                if !bound_slots.insert(slot.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-PORT-COLLISION",
                        message: format!("slot '{slot}' bound more than once on '{component}'"),
                        span: *span,
                    });
                } else {
                    reserve_generated_key(
                        &mut generated_keys,
                        slot,
                        "slot",
                        component,
                        *span,
                        diags,
                    );
                }
                let col_src = resolve_source_path(
                    from,
                    primary_ctx,
                    &mounted_ctxs,
                    qualify_runtime,
                    row_scope,
                    index,
                    *span,
                    diags,
                );
                let mut elem_type: Option<String> = None;
                if let Some(ref ft) = col_src.field_type {
                    let clean = ft.trim().trim_end_matches('?').trim();
                    if let Some(inner) = clean.strip_suffix("[]") {
                        elem_type = Some(inner.trim().to_string());
                    } else {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-NOT-COLLECTION",
                            message: format!(
                                "`each {slot} <- {from}` expects a collection (`T[]`), got '{ft}'"
                            ),
                            span: *span,
                        });
                    }
                }
                let elem_struct = elem_type.as_deref().and_then(|et| {
                    match lookup_type_def(col_src.owner_ctx.as_deref(), &mounted_ctxs, index, et) {
                        Some(MachineTypeDef::Struct(fields)) => Some(fields),
                        _ => None,
                    }
                });
                if let Some(ef) = elem_struct {
                    if !ef.is_empty() && !ef.contains_key(key) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-UNKNOWN-KEY",
                            message: format!(
                                "`each {slot}` key '{key}' not found on element struct '{}'",
                                elem_type.as_deref().unwrap_or("row")
                            ),
                            span: *span,
                        });
                    }
                } else if let Some(ref et) = elem_type {
                    if is_primitive_or_array_type(et) {
                        diags.push(ResolveDiagnostic {
                            code: "PCM-UNKNOWN-KEY",
                            message: format!(
                                "`each {slot}` key '{key}' cannot index primitive collection element type '{et}'"
                            ),
                            span: *span,
                        });
                    }
                }

                let child_row_scope = RowScope {
                    owner_ctx: col_src.owner_ctx.clone(),
                    elem_type: elem_type.clone(),
                    scope_prefix: col_src.canonical_path.clone(),
                };

                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: col_src.canonical_path,
                    to: format!("{component}.{slot}"),
                    kind: "slot".into(),
                    transforms: Vec::new(),
                    extern_adapter: None,
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink: None,
                });

                let rbody = match body {
                    EachBody::Inline {
                        component: row_comp_opt,
                        items: row_items,
                    } => {
                        if index.has_ui_manifests && row_comp_opt.is_none() {
                            diags.push(ResolveDiagnostic {
                                code: "PCM-MISSING-ROW-COMPONENT",
                                message: format!(
                                    "`each {slot}` must specify an explicit row component (`=> ComponentName`) when ui.manifest.v1 is provided"
                                ),
                                span: *span,
                            });
                        }
                        let target_comp = row_comp_opt
                            .as_deref()
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| format!("{component}.{slot}"));
                        let row_comp_info = row_comp_opt
                            .as_deref()
                            .and_then(|c| index.components.get(c));
                        if index.has_ui_manifests {
                            if let Some(rc) = row_comp_opt {
                                if row_comp_info.is_none() {
                                    diags.push(ResolveDiagnostic {
                                        code: "PCM-UNKNOWN-COMPONENT",
                                        message: format!(
                                            "inline row component '{rc}' not found in ui.manifest.v1"
                                        ),
                                        span: *span,
                                    });
                                }
                            }
                        }
                        let row_inst = format!("{instance_path}.each[{slot}].{target_comp}");
                        if let Some(rc) = row_comp_opt {
                            mounted_instances.push(MountedInstanceEvidence {
                                instance: row_inst.clone(),
                                component: rc.clone(),
                            });
                        }
                        let r = resolve_items(
                            &target_comp,
                            &row_inst,
                            row_comp_info,
                            primary_ctx,
                            eff_machines,
                            qualify_runtime,
                            Some(&child_row_scope),
                            row_items,
                            index,
                            mounted_instances,
                            edges,
                            expanded_wildcards,
                            diags,
                        );
                        ResolvedEachBody::Inline {
                            component: row_comp_opt.clone(),
                            props: r.props,
                            signals: r.signals,
                            sub_mounts: r.sub_mounts,
                            when_mounts: r.when_mounts,
                            match_mounts: r.match_mounts,
                            nested_each: r.each_blocks,
                            extern_slots: r.extern_slots,
                        }
                    }
                    EachBody::Match { discriminant, arms } => {
                        let mut valid_variants: Option<Vec<String>> = None;
                        if let Some(ef) = elem_struct {
                            if !ef.is_empty() {
                                if let Some(disc_ty) = ef.get(discriminant) {
                                    valid_variants = resolve_enum_variants(
                                        col_src.owner_ctx.as_deref(),
                                        &mounted_ctxs,
                                        index,
                                        disc_ty,
                                    );
                                } else {
                                    diags.push(ResolveDiagnostic {
                                        code: "PCM-UNKNOWN-FIELD",
                                        message: format!(
                                            "`match {discriminant}` field not found on element struct '{}'",
                                            elem_type.as_deref().unwrap_or("row")
                                        ),
                                        span: *span,
                                    });
                                }
                            }
                        }
                        let mut rarms = Vec::new();
                        for arm in arms {
                            if let Some(ref vv) = valid_variants {
                                if !vv.iter().any(|v| v == &arm.variant) {
                                    diags.push(ResolveDiagnostic {
                                        code: "PCM-UNKNOWN-VARIANT",
                                        message: format!(
                                            "match variant '{}' is not a valid variant for `{discriminant}` (available: {:?})",
                                            arm.variant, vv
                                        ),
                                        span: arm.span,
                                    });
                                }
                            }
                            let arm_info = index.components.get(&arm.component);
                            if index.has_ui_manifests && arm_info.is_none() {
                                diags.push(ResolveDiagnostic {
                                    code: "PCM-UNKNOWN-COMPONENT",
                                    message: format!(
                                        "match arm component '{}' not found in ui.manifest.v1",
                                        arm.component
                                    ),
                                    span: arm.span,
                                });
                            }
                            let arm_inst = format!(
                                "{instance_path}.each[{slot}].match[{}].{}",
                                arm.variant, arm.component
                            );
                            mounted_instances.push(MountedInstanceEvidence {
                                instance: arm_inst.clone(),
                                component: arm.component.clone(),
                            });
                            let r = resolve_items(
                                &arm.component,
                                &arm_inst,
                                arm_info,
                                primary_ctx,
                                eff_machines,
                                qualify_runtime,
                                Some(&child_row_scope),
                                &arm.items,
                                index,
                                mounted_instances,
                                edges,
                                expanded_wildcards,
                                diags,
                            );
                            rarms.push(ResolvedMatchArm {
                                variant: arm.variant.clone(),
                                component: arm.component.clone(),
                                props: r.props,
                                signals: r.signals,
                                sub_mounts: r.sub_mounts,
                                when_mounts: r.when_mounts,
                                match_mounts: r.match_mounts,
                                nested_each: r.each_blocks,
                                extern_slots: r.extern_slots,
                            });
                        }
                        ResolvedEachBody::Match {
                            discriminant: discriminant.clone(),
                            arms: rarms,
                        }
                    }
                };
                each_blocks.push(ResolvedEach {
                    slot: slot.clone(),
                    from: col_src.runtime_path,
                    key: key.clone(),
                    body: rbody,
                });
            }
            MountItem::ExternSlot {
                slot,
                adapter,
                from,
                transforms,
                span,
            } => {
                let port_info = comp_info.and_then(|c| c.ports.get(slot));
                validate_slot_port(comp_info, component, slot, *span, diags);
                if !bound_slots.insert(slot.clone()) {
                    diags.push(ResolveDiagnostic {
                        code: "PCM-PORT-COLLISION",
                        message: format!("slot '{slot}' bound more than once on '{component}'"),
                        span: *span,
                    });
                } else {
                    reserve_generated_key(
                        &mut generated_keys,
                        slot,
                        "slot",
                        component,
                        *span,
                        diags,
                    );
                }
                let (src_edge, runtime_from) = if let Some(f) = from {
                    let rs = resolve_source_path(
                        f,
                        primary_ctx,
                        &mounted_ctxs,
                        qualify_runtime,
                        row_scope,
                        index,
                        *span,
                        diags,
                    );
                    (rs.canonical_path, Some(rs.runtime_path))
                } else {
                    (format!("{primary_ctx}.slot:{slot}"), None)
                };
                let sink = infer_sink(slot, port_info.and_then(|p| p.sink.as_deref()));
                extern_slots.push(ResolvedExternSlot {
                    slot: slot.clone(),
                    adapter: adapter.clone(),
                    from: runtime_from,
                    transforms: transforms.clone(),
                });
                edges.push(ResolvedEdge {
                    instance: instance_path.to_string(),
                    from: src_edge,
                    to: format!("{component}.{slot}"),
                    kind: "extern".into(),
                    transforms: transforms.clone(),
                    extern_adapter: Some(adapter.clone()),
                    wildcard: false,
                    wildcard_pattern: None,
                    privileged: false,
                    sink,
                });
            }
        }
    }

    ResolvedItems {
        props,
        signals,
        sub_mounts,
        when_mounts,
        match_mounts,
        each_blocks,
        extern_slots,
    }
}
