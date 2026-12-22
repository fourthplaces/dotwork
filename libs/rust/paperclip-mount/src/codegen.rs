//! Strict, zero-`any` TypeScript code generators for `--target react` and `--target dom`.
//!
//! Guarantees:
//! 1. Full feature parity across React TSX and Direct-DOM TS:
//!    - Arbitrary recursive `each` nesting with unique non-shadowing scope variables & keyed
//!      reconciliation (reusing DOM nodes on reorder/update, destroying removed children).
//!    - `match` variant arms including nested `when_mounts`, `each`, and `extern` slots.
//!    - Typed `extern` adapter slots with real mount/update/destroy lifecycle.
//!    - Canonical signal payloads (shared 1:1 with `resolve.rs` & `binding.evidence.v1`).
//!    - Hygienic callback parameter names (`_p0`, `_p1`, ...) that never shadow outer bindings.
//! 2. Deduplicated OR-merged `*Disabled` state gating (`Boolean(explicit) || (!canAccept(...))`)
//!    PLUS direct `handle.setSignalDisabled?.(signal, disabled)` calls on Direct-DOM handles.
//! 3. Exact structural compatibility with `@dotwork/pc-dom` `PcDomHandle` & `SlotHandle` (passes
//!    real child `handle.root` nodes into `SlotHandle.set(...)` — zero `[object Object]`), with
//!    full initialization-failure rollback so zero listeners or child handles leak on error.
//! 4. Shared strict-TS helpers: `_getPath`, `_readPayloadField`, linear throwing `_applyTransforms`,
//!    strict `_safeUrl` (rejects non-strings & unsafe schemes to `"about:blank"`), `_asCollection`,
//!    `_checkedKey`, `_renderComp`, `_createDomComp`, and `_createDomExtern`.

use std::collections::{BTreeMap, BTreeSet};

use crate::resolve::{
    ResolvedEach, ResolvedEachBody, ResolvedExternSlot, ResolvedMatchMount, ResolvedMount,
    ResolvedPayloadField, ResolvedPayloadValue, ResolvedPropBind, ResolvedScrollBind,
    ResolvedSignalBind, ResolvedWhenMount,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    React,
    Dom,
}

impl TargetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TargetKind::React => "react",
            TargetKind::Dom => "dom",
        }
    }
}

fn cap_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}

fn path_segments_js(segs: &[&str]) -> String {
    let parts: Vec<String> = segs.iter().map(|s| js_str(s)).collect();
    format!("[{}]", parts.join(", "))
}

/// Generates a strict-TS safe nested lookup via `_getPath(root, ["a", "b"])` (zero TS2339/TS18046).
fn view_path_expr(path: &str, scope_var: Option<&str>) -> String {
    if let Some(sv) = scope_var {
        if let Some(rest) = path
            .strip_prefix("row.")
            .or_else(|| path.strip_prefix("item."))
        {
            let segs: Vec<&str> = rest.split('.').collect();
            return format!("_getPath({sv}, {})", path_segments_js(&segs));
        }
    }
    let segs: Vec<&str> = path.split('.').collect();
    format!("_getPath(views, {})", path_segments_js(&segs))
}

/// Applies transforms linearly in a single helper call (never duplicates the source expression).
fn apply_transforms_linear(base: String, transforms: &[String]) -> String {
    if transforms.is_empty() {
        return base;
    }
    let names: Vec<String> = transforms.iter().map(|t| js_str(t)).collect();
    format!(
        "_applyTransforms({base}, [{}], transforms)",
        names.join(", ")
    )
}

fn prop_value_expr(p: &ResolvedPropBind, scope_var: Option<&str>) -> String {
    let base = apply_transforms_linear(view_path_expr(&p.from, scope_var), &p.transforms);
    if p.is_url_sink {
        format!("_safeUrl({base})")
    } else {
        base
    }
}

/// Renders canonical payload object from `ResolvedPayloadField` list (identical across React & DOM!).
fn payload_object_expr(
    fields: &[ResolvedPayloadField],
    scope_var: Option<&str>,
    dom_payload_var: Option<&str>,
    react_param_map: Option<&BTreeMap<String, String>>,
) -> Option<String> {
    if fields.is_empty() {
        return None;
    }
    let entries: Vec<String> = fields
        .iter()
        .map(|f| {
            let v_expr = match &f.value {
                ResolvedPayloadValue::Path(p) => view_path_expr(p, scope_var),
                ResolvedPayloadValue::StringLit(s) => js_str(s),
                ResolvedPayloadValue::BoolLit(b) => {
                    if *b {
                        "true".into()
                    } else {
                        "false".into()
                    }
                }
                ResolvedPayloadValue::IntLit(n) => n.to_string(),
                ResolvedPayloadValue::NullLit => "null".into(),
                ResolvedPayloadValue::SignalParam(name) => {
                    if let Some(pv) = dom_payload_var {
                        format!("_readPayloadField({pv}, {})", js_str(name))
                    } else if let Some(pmap) = react_param_map {
                        pmap.get(name).cloned().unwrap_or_else(|| name.clone())
                    } else {
                        name.clone()
                    }
                }
            };
            format!("{}: {v_expr}", js_str(&f.key))
        })
        .collect();
    Some(format!("{{ {} }}", entries.join(", ")))
}

fn emit_shared_helpers(out: &mut String) {
    out.push_str(
        "export type PcmTransformFn = (value: unknown) => unknown;\n\
export type PcmTransformRegistry = Readonly<Record<string, PcmTransformFn>>;\n\n\
function _getPath(root: unknown, segs: readonly string[]): unknown {\n\
  let cur: unknown = root;\n\
  for (const seg of segs) {\n\
    if (cur === null || cur === undefined || typeof cur !== \"object\") return undefined;\n\
    cur = (cur as Readonly<Record<string, unknown>>)[seg];\n\
  }\n\
  return cur;\n\
}\n\n\
function _applyTransforms(value: unknown, names: readonly string[], transforms: PcmTransformRegistry): unknown {\n\
  let cur: unknown = value;\n\
  for (const name of names) {\n\
    const fn = transforms[name];\n\
    if (typeof fn !== \"function\") {\n\
      throw new Error(`pcm: missing required transform \"${name}\"`);\n\
    }\n\
    cur = fn(cur);\n\
  }\n\
  return cur;\n\
}\n\n\
const _SAFE_DATA_IMG_RE = /^data:image\\/(png|jpe?g|webp|gif|avif);base64,[a-z0-9+/=\\s]+$/i;\n\
const _SAFE_HTTP_RE = /^https?:/i;\n\
const _SAFE_NAV_SCHEME_RE = /^(https?:|mailto:|tel:|\\/(?![/\\\\])|#|\\.\\.?\\/)/i;\n\
const _SAFE_REL_PATH_RE = /^(\\/(?![/\\\\])|\\.\\.?\\/)/;\n\n\
function _safeUrl(raw: unknown, destination: \"any\" | \"navigation\" | \"image\" | \"bundledAsset\" = \"any\"): string {\n\
  if (typeof raw !== \"string\") return \"about:blank\";\n\
  const cleaned = raw.replace(/[\\u0000-\\u001F\\u007F]+/g, \"\").trim();\n\
  if (!cleaned || /^(?:\\/\\/|\\/\\\\|\\\\)/.test(cleaned)) return \"about:blank\";\n\
  const isDataImg = _SAFE_DATA_IMG_RE.test(cleaned);\n\
  const isHttp = _SAFE_HTTP_RE.test(cleaned);\n\
  const colonIdx = cleaned.indexOf(\":\");\n\
  const slashIdx = cleaned.indexOf(\"/\");\n\
  const isPlainRel = colonIdx === -1 || (slashIdx !== -1 && slashIdx < colonIdx);\n\
  if (destination === \"navigation\") {\n\
    return (_SAFE_NAV_SCHEME_RE.test(cleaned) || isPlainRel) ? cleaned : \"about:blank\";\n\
  }\n\
  if (destination === \"image\") {\n\
    return (isHttp || isDataImg || _SAFE_REL_PATH_RE.test(cleaned) || isPlainRel) ? cleaned : \"about:blank\";\n\
  }\n\
  if (destination === \"bundledAsset\") {\n\
    return (isDataImg || _SAFE_REL_PATH_RE.test(cleaned) || isPlainRel) ? cleaned : \"about:blank\";\n\
  }\n\
  if (_SAFE_NAV_SCHEME_RE.test(cleaned) || isDataImg || isPlainRel) {\n\
    return cleaned;\n\
  }\n\
  return \"about:blank\";\n\
}\n\n\
function _asCollection(raw: unknown, slot: string): ReadonlyArray<Readonly<Record<string, unknown>>> {\n\
  if (raw === null || raw === undefined) return [];\n\
  if (!Array.isArray(raw)) {\n\
    throw new Error(`pcm: expected array collection for slot \"${slot}\"`);\n\
  }\n\
  return raw as ReadonlyArray<Readonly<Record<string, unknown>>>;\n\
}\n\n\
function _checkedKey(item: Readonly<Record<string, unknown>>, keyField: string, slot: string, seen: Set<string>): string {\n\
  const raw = item[keyField];\n\
  if (raw === null || raw === undefined || raw === \"\") {\n\
    throw new Error(`pcm: missing collection key \"${keyField}\" in slot \"${slot}\"`);\n\
  }\n\
  const k = String(raw);\n\
  if (seen.has(k)) {\n\
    throw new Error(`pcm: duplicate collection key \"${k}\" in slot \"${slot}\"`);\n\
  }\n\
  seen.add(k);\n\
  return k;\n\
}\n\n\
function _discriminant(raw: unknown): string {\n\
  if (raw !== null && typeof raw === \"object\" && \"kind\" in raw) {\n\
    return String((raw as Readonly<Record<string, unknown>>).kind ?? \"\");\n\
  }\n\
  return String(raw ?? \"\");\n\
}\n\n",
    );
}

fn gate_expr(sends: &[String], can_accept_fn: &str) -> String {
    let entries: Vec<(String, Option<String>)> = sends.iter().map(|s| (s.clone(), None)).collect();
    gate_expr_with_keys(&entries, can_accept_fn)
}

fn gate_expr_with_keys(entries: &[(String, Option<String>)], can_accept_fn: &str) -> String {
    let call_one = |(s, key_expr): &(String, Option<String>)| match key_expr {
        Some(ke) => format!("{can_accept_fn}({}, {ke})", js_str(s)),
        None => format!("{can_accept_fn}({})", js_str(s)),
    };
    if entries.len() == 1 {
        format!("!{}", call_one(&entries[0]))
    } else {
        let ors: Vec<String> = entries.iter().map(call_one).collect();
        format!("!({})", ors.join(" || "))
    }
}

fn signal_accept_key_expr(
    s: &ResolvedSignalBind,
    scope_var: Option<&str>,
    row_key_var: Option<&str>,
) -> Option<String> {
    // Prefer an explicit identity argument on the dispatched fact (e.g. `closeItem(id: row.itemId)`
    // or `cancelJob(jobId: ui.activeJobId)`) over the collection reconciliation key!
    let is_id_key = |k: &str| k == "id" || k == "key" || k.ends_with("Id") || k.ends_with("_id");
    for pf in &s.payload_fields {
        if !is_id_key(&pf.key) {
            continue;
        }
        match &pf.value {
            ResolvedPayloadValue::Path(p) => {
                return Some(format!("_asAcceptKey({})", view_path_expr(p, scope_var)));
            }
            ResolvedPayloadValue::StringLit(lit) => return Some(js_str(lit)),
            ResolvedPayloadValue::IntLit(n) => return Some(n.to_string()),
            _ => {}
        }
    }
    row_key_var.map(str::to_string)
}

// ── React TSX Codegen ────────────────────────────────────────────────────────

fn ts_prop_key(name: &str) -> String {
    let valid_ident = !name.is_empty()
        && name.chars().enumerate().all(|(i, c)| {
            c == '_' || c == '$' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit())
        });
    if valid_ident {
        name.to_string()
    } else {
        js_str(name)
    }
}

fn manifest_type_to_ts(raw_ty: &str) -> String {
    let base = raw_ty.trim().trim_end_matches('?').trim();
    match base {
        "string" => "string".to_string(),
        "bool" | "boolean" => "boolean".to_string(),
        "int" | "float" | "number" | "i64" | "f64" | "u64" => "number".to_string(),
        "string[]" | "List<string>" => "readonly string[]".to_string(),
        "bool[]" | "boolean[]" | "List<bool>" | "List<boolean>" => "readonly boolean[]".to_string(),
        "int[]" | "float[]" | "number[]" | "List<int>" | "List<float>" | "List<number>" => {
            "readonly number[]".to_string()
        }
        _ => "never".to_string(),
    }
}

#[derive(Default)]
struct ReactMountContract {
    /// Component name -> guaranteed bound props across EVERY render site of that component.
    components: BTreeMap<String, BTreeMap<String, String>>,
    /// Distinct `extern` adapter names referenced anywhere in the mount subtree.
    externs: BTreeSet<String>,
    /// Contexts declared anywhere in this mount subtree (root + nested `when` mounts).
    contexts: Vec<String>,
    /// Context name -> required view names (`views.<name>()`).
    views_by_ctx: BTreeMap<String, BTreeSet<String>>,
    /// Context name -> whether any view path used `<ctx>.<view>` qualification.
    ctx_prefixed_views: BTreeSet<String>,
    /// Whether any view path used unqualified `<view>.<field>` (implicit primary context).
    has_unqualified_views: bool,
    /// Context name -> fact name -> manifest payload field types (`None` = 0-arg fact).
    facts_by_ctx: BTreeMap<String, BTreeMap<String, Option<BTreeMap<String, String>>>>,
}

impl ReactMountContract {
    fn ensure_context(&mut self, ctx: &str) {
        if !ctx.is_empty() && !self.contexts.iter().any(|c| c == ctx) {
            self.contexts.push(ctx.to_string());
        }
    }

    fn record_component_site(&mut self, comp_name: &str, site_props: BTreeMap<String, String>) {
        match self.components.get_mut(comp_name) {
            None => {
                self.components.insert(comp_name.to_string(), site_props);
            }
            Some(existing) => {
                existing.retain(|k, ty| match site_props.get(k) {
                    Some(other_ty) => {
                        if ty != other_ty {
                            *ty = "never".to_string();
                        }
                        true
                    }
                    None => false,
                });
            }
        }
    }

    fn record_view_path(&mut self, path: &str, primary_ctx: &str) {
        let trimmed = path.strip_prefix('!').unwrap_or(path);
        if trimmed.starts_with("row.") || trimmed.starts_with("item.") {
            return;
        }
        let segs: Vec<&str> = trimmed.split('.').collect();
        if segs.is_empty() || segs[0].is_empty() {
            return;
        }
        if segs.len() >= 2 && self.contexts.iter().any(|c| c == segs[0]) {
            let ctx = segs[0];
            let view = segs[1];
            self.ctx_prefixed_views.insert(ctx.to_string());
            self.views_by_ctx
                .entry(ctx.to_string())
                .or_default()
                .insert(view.to_string());
        } else if !primary_ctx.is_empty() {
            self.has_unqualified_views = true;
            self.views_by_ctx
                .entry(primary_ctx.to_string())
                .or_default()
                .insert(segs[0].to_string());
        }
    }

    fn record_signal_fact(&mut self, s: &ResolvedSignalBind, primary_ctx: &str) {
        let (ctx, fact) = if !s.owner_ctx.is_empty() && !s.fact_name.is_empty() {
            (s.owner_ctx.as_str(), s.fact_name.as_str())
        } else if let Some((c, f)) = s.send.split_once('.') {
            if self.contexts.iter().any(|known| known == c) && !f.is_empty() {
                (c, f)
            } else {
                (primary_ctx, s.send.as_str())
            }
        } else {
            (primary_ctx, s.send.as_str())
        };
        if ctx.is_empty() || fact.is_empty() {
            return;
        }
        self.ensure_context(ctx);
        let payload_schema: Option<BTreeMap<String, String>> = if !s.fact_fields.is_empty() {
            Some(s.fact_fields.clone())
        } else if !s.payload_fields.is_empty() {
            Some(
                s.payload_fields
                    .iter()
                    .map(|pf| (pf.key.clone(), "any".to_string()))
                    .collect(),
            )
        } else {
            None
        };
        self.facts_by_ctx
            .entry(ctx.to_string())
            .or_default()
            .entry(fact.to_string())
            .or_insert(payload_schema);
    }
}

fn collect_site_props(
    props: &[ResolvedPropBind],
    signals: &[ResolvedSignalBind],
    sub_mounts: &[ResolvedMount],
    when_mounts: &[ResolvedWhenMount],
    match_mounts: &[ResolvedMatchMount],
    each_blocks: &[ResolvedEach],
    extern_slots: &[ResolvedExternSlot],
) -> BTreeMap<String, String> {
    let mut auto_disabled: BTreeSet<String> = BTreeSet::new();
    for s in signals {
        if s.auto_disable {
            auto_disabled.insert(format!("{}Disabled", s.signal));
        }
    }
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for p in props {
        let ty = if auto_disabled.contains(&p.prop) {
            "boolean".to_string()
        } else if p.is_url_sink {
            "string".to_string()
        } else if let Some(ref vty) = p.value_type {
            manifest_type_to_ts(vty)
        } else {
            "never".to_string()
        };
        map.insert(p.prop.clone(), ty);
    }
    for s in signals {
        let params: Vec<String> = (0..s.signal_params.len())
            .map(|i| format!("_p{i}?: unknown"))
            .collect();
        map.insert(
            format!("on{}", cap_first(&s.signal)),
            format!("({}) => void", params.join(", ")),
        );
        if s.auto_disable {
            map.insert(format!("{}Disabled", s.signal), "boolean".to_string());
        }
    }
    for sm in sub_mounts {
        let slot = sm.at_slot.as_deref().unwrap_or(&sm.component);
        map.insert(slot.to_string(), "React.ReactNode".to_string());
    }
    for wm in when_mounts {
        let slot = wm.mount.at_slot.as_deref().unwrap_or(&wm.mount.component);
        map.insert(slot.to_string(), "React.ReactNode".to_string());
    }
    for mm in match_mounts {
        map.insert(mm.slot.clone(), "React.ReactNode".to_string());
    }
    for each in each_blocks {
        map.insert(each.slot.clone(), "React.ReactNode".to_string());
    }
    for ex in extern_slots {
        map.insert(ex.slot.clone(), "React.ReactNode".to_string());
    }
    map
}

#[allow(clippy::too_many_arguments)]
fn walk_contract_subtree(
    comp_name: &str,
    props: &[ResolvedPropBind],
    signals: &[ResolvedSignalBind],
    sub_mounts: &[ResolvedMount],
    when_mounts: &[ResolvedWhenMount],
    match_mounts: &[ResolvedMatchMount],
    each_blocks: &[ResolvedEach],
    extern_slots: &[ResolvedExternSlot],
    primary_ctx: &str,
    out: &mut ReactMountContract,
) {
    let site_props = collect_site_props(
        props,
        signals,
        sub_mounts,
        when_mounts,
        match_mounts,
        each_blocks,
        extern_slots,
    );
    out.record_component_site(comp_name, site_props);

    for p in props {
        out.record_view_path(&p.from, primary_ctx);
    }
    for s in signals {
        out.record_signal_fact(s, primary_ctx);
        for f in &s.payload_fields {
            if let ResolvedPayloadValue::Path(ref p) = f.value {
                out.record_view_path(p, primary_ctx);
            }
        }
    }
    for sm in sub_mounts {
        for spec in &sm.machines {
            let c = spec.split('.').next().unwrap_or(spec);
            out.ensure_context(c);
        }
        let child_primary = if sm.primary_context.is_empty() {
            primary_ctx
        } else {
            out.ensure_context(&sm.primary_context);
            &sm.primary_context
        };
        walk_contract_subtree(
            &sm.component,
            &sm.props,
            &sm.signals,
            &sm.sub_mounts,
            &sm.when_mounts,
            &sm.match_mounts,
            &sm.each_blocks,
            &sm.extern_slots,
            child_primary,
            out,
        );
    }
    for wm in when_mounts {
        out.record_view_path(&wm.cond, primary_ctx);
        for spec in &wm.mount.machines {
            let c = spec.split('.').next().unwrap_or(spec);
            out.ensure_context(c);
        }
        let child_primary = if wm.mount.primary_context.is_empty() {
            primary_ctx
        } else {
            out.ensure_context(&wm.mount.primary_context);
            &wm.mount.primary_context
        };
        walk_contract_subtree(
            &wm.mount.component,
            &wm.mount.props,
            &wm.mount.signals,
            &wm.mount.sub_mounts,
            &wm.mount.when_mounts,
            &wm.mount.match_mounts,
            &wm.mount.each_blocks,
            &wm.mount.extern_slots,
            child_primary,
            out,
        );
    }
    for mm in match_mounts {
        out.record_view_path(&mm.discriminant, primary_ctx);
        for arm in &mm.arms {
            for spec in &arm.mount.machines {
                let c = spec.split('.').next().unwrap_or(spec);
                out.ensure_context(c);
            }
            let child_primary = if arm.mount.primary_context.is_empty() {
                primary_ctx
            } else {
                out.ensure_context(&arm.mount.primary_context);
                &arm.mount.primary_context
            };
            walk_contract_subtree(
                &arm.mount.component,
                &arm.mount.props,
                &arm.mount.signals,
                &arm.mount.sub_mounts,
                &arm.mount.when_mounts,
                &arm.mount.match_mounts,
                &arm.mount.each_blocks,
                &arm.mount.extern_slots,
                child_primary,
                out,
            );
        }
    }
    for each in each_blocks {
        out.record_view_path(&each.from, primary_ctx);
        match &each.body {
            ResolvedEachBody::Inline {
                component,
                props,
                signals,
                sub_mounts,
                when_mounts,
                match_mounts,
                nested_each,
                extern_slots,
                ..
            } => {
                let target = component.as_deref().unwrap_or(&each.slot);
                walk_contract_subtree(
                    target,
                    props,
                    signals,
                    sub_mounts,
                    when_mounts,
                    match_mounts,
                    nested_each,
                    extern_slots,
                    primary_ctx,
                    out,
                );
            }
            ResolvedEachBody::Match { arms, .. } => {
                for arm in arms {
                    walk_contract_subtree(
                        &arm.component,
                        &arm.props,
                        &arm.signals,
                        &arm.sub_mounts,
                        &arm.when_mounts,
                        &arm.match_mounts,
                        &arm.nested_each,
                        &arm.extern_slots,
                        primary_ctx,
                        out,
                    );
                }
            }
        }
    }
    for ex in extern_slots {
        out.externs.insert(ex.adapter.clone());
        if let Some(ref f) = ex.from {
            out.record_view_path(f, primary_ctx);
        }
    }
}

fn collect_react_mount_contract(m: &ResolvedMount) -> ReactMountContract {
    let mut contract = ReactMountContract::default();
    for spec in &m.machines {
        let ctx = spec.split('.').next().unwrap_or(spec);
        contract.ensure_context(ctx);
    }
    if contract.contexts.is_empty() && !m.primary_context.is_empty() {
        contract.ensure_context(&m.primary_context);
    }
    walk_contract_subtree(
        &m.component,
        &m.props,
        &m.signals,
        &m.sub_mounts,
        &m.when_mounts,
        &m.match_mounts,
        &m.each_blocks,
        &m.extern_slots,
        &m.primary_context,
        &mut contract,
    );
    contract
}

fn format_machine_handle_type(
    views: Option<&BTreeSet<String>>,
    facts: Option<&BTreeMap<String, Option<BTreeMap<String, String>>>>,
) -> String {
    let views_ty = match views {
        Some(vs) if !vs.is_empty() => {
            let fields: Vec<String> = vs
                .iter()
                .map(|v| format!("readonly {}: () => unknown", ts_prop_key(v)))
                .collect();
            format!("{{ {} }}", fields.join("; "))
        }
        _ => "object".to_string(),
    };
    let in_ty = match facts {
        Some(fs) if !fs.is_empty() => {
            let fields: Vec<String> = fs
                .iter()
                .map(|(fname, payload_opt)| {
                    let sig = match payload_opt {
                        None => "() => void".to_string(),
                        Some(fmap) if fmap.is_empty() => "() => void".to_string(),
                        Some(fmap) => {
                            let pfields: Vec<String> = fmap
                                .iter()
                                .map(|(k, ty)| {
                                    let ts_ty = if ty.trim().ends_with('?') {
                                        format!("{} | null", manifest_type_to_ts(ty))
                                    } else {
                                        manifest_type_to_ts(ty)
                                    };
                                    format!("readonly {}: {ts_ty}", ts_prop_key(k))
                                })
                                .collect();
                            format!("(payload: {{ {} }}) => void", pfields.join("; "))
                        }
                    };
                    format!("readonly {}: {sig}", ts_prop_key(fname))
                })
                .collect();
            format!("{{ {} }}", fields.join("; "))
        }
        _ => "object".to_string(),
    };
    format!("PcmMachineHandle<{views_ty}, {in_ty}>")
}

pub fn emit_react_mounts(mounts: &[ResolvedMount]) -> String {
    let mut out = String::new();
    out.push_str("// Auto-generated by `paperclip-mount` (.pcm) — DO NOT EDIT BY HAND.\n");
    out.push_str("import * as React from \"react\";\n\n");
    emit_shared_helpers(&mut out);
    out.push_str(
        "export type PcmComponentRegistry = Readonly<Record<string, React.ComponentType<Readonly<Record<string, unknown>>>>>;\n\
export type PcmExternRegistry = Readonly<Record<string, React.ComponentType<{ readonly data?: unknown }>>>;\n\n\
export interface PcmMachineHandle<\n\
  TViews extends object = Readonly<Record<string, () => unknown>>,\n\
  TIn extends object = Readonly<Record<string, (...args: never[]) => void>>,\n\
> {\n\
  readonly views: TViews;\n\
  readonly in: TIn;\n\
  readonly canAccept: (fact: string, key?: string | number) => boolean;\n\
  readonly subscribe: (listener: () => void) => () => void;\n\
  readonly getSnapshot: () => unknown;\n\
}\n\n\
export interface PcmMountProps<\n\
  TComponents extends object = PcmComponentRegistry,\n\
  TExterns extends object = PcmExternRegistry,\n\
> {\n\
  readonly views: Readonly<Record<string, unknown>>;\n\
  readonly send: (fact: string, payload?: Readonly<Record<string, unknown>>) => void;\n\
  readonly canAccept: (fact: string, key?: string | number) => boolean;\n\
  readonly components: TComponents;\n\
  readonly externs?: TExterns | undefined;\n\
  readonly transforms?: PcmTransformRegistry | undefined;\n\
}\n\n\
function _renderComp(\n\
  registry: object,\n\
  name: string,\n\
  props: Readonly<Record<string, unknown>>,\n\
  key?: string,\n\
): React.ReactElement {\n\
  const Comp = (registry as Readonly<Record<string, React.ComponentType<Readonly<Record<string, unknown>>> | undefined>>)[name];\n\
  if (!Comp) {\n\
    throw new Error(`pcm: missing registered component \"${name}\"`);\n\
  }\n\
  return key !== undefined ? React.createElement(Comp, { ...props, key }) : React.createElement(Comp, props);\n\
}\n\n\
function _renderExtern(\n\
  externs: object | undefined,\n\
  adapter: string,\n\
  data: unknown,\n\
): React.ReactElement {\n\
  const Ext = externs\n\
    ? (externs as Readonly<Record<string, React.ComponentType<{ readonly data?: unknown }> | undefined>>)[adapter]\n\
    : undefined;\n\
  if (!Ext) {\n\
    throw new Error(`pcm: missing extern adapter ${adapter}`);\n\
  }\n\
  return React.createElement(Ext, { data });\n\
}\n\n\
function _evalView(entry: unknown): unknown {\n\
  return typeof entry === \"function\" ? (entry as () => unknown)() : entry;\n\
}\n\n\
function _readMachineViews(machine: PcmMachineHandle<object, object>, viewNames: readonly string[]): Readonly<Record<string, unknown>> {\n\
  const src = machine.views as Readonly<Record<string, unknown>>;\n\
  const out: Record<string, unknown> = {};\n\
  for (const k of viewNames) {\n\
    out[k] = _evalView(src[k]);\n\
  }\n\
  return out;\n\
}\n\n\
function _dispatchMachine(\n\
  machine: PcmMachineHandle<object, object>,\n\
  fact: string,\n\
  payload?: Readonly<Record<string, unknown>>,\n\
): void {\n\
  const fn = (machine.in as Readonly<Record<string, unknown>>)[fact];\n\
  if (typeof fn !== \"function\") {\n\
    throw new Error(`pcm: machine handle missing in.${fact}`);\n\
  }\n\
  if (payload !== undefined) {\n\
    (fn as (arg: Readonly<Record<string, unknown>>) => void)(payload);\n\
  } else {\n\
    (fn as () => void)();\n\
  }\n\
}\n\n\
function _asAcceptKey(raw: unknown): string | number | undefined {\n\
  return typeof raw === \"string\" || typeof raw === \"number\" ? raw : undefined;\n\
}\n\n\
function _usePcmSub(machine: { readonly subscribe: (listener: () => void) => () => void; readonly getSnapshot: () => unknown }): void {\n\
  const verRef = React.useRef(0);\n\
  const snapRef = React.useRef<unknown>(undefined);\n\
  const tokenRef = React.useRef(0);\n\
  const sub = React.useCallback(\n\
    (onStoreChange: () => void) =>\n\
      machine.subscribe(() => {\n\
        verRef.current += 1;\n\
        onStoreChange();\n\
      }),\n\
    [machine],\n\
  );\n\
  const getToken = (): number => {\n\
    const snap = machine.getSnapshot();\n\
    if (snap !== snapRef.current) {\n\
      snapRef.current = snap;\n\
      tokenRef.current += 1;\n\
    }\n\
    return tokenRef.current + verRef.current;\n\
  };\n\
  React.useSyncExternalStore(sub, getToken, getToken);\n\
}\n\n\
void _getPath;\n\
void _applyTransforms;\n\
void _safeUrl;\n\
void _asCollection;\n\
void _checkedKey;\n\
void _discriminant;\n\
void _renderComp;\n\
void _renderExtern;\n\
void _readMachineViews;\n\
void _dispatchMachine;\n\
void _asAcceptKey;\n\
void _usePcmSub;\n\n",
    );

    for m in mounts {
        emit_react_mount_fn(&mut out, m);
    }
    out
}

fn emit_react_mount_fn(out: &mut String, m: &ResolvedMount) {
    let comp = &m.component;
    let fn_name = format!("{comp}Mount");
    let comps_iface = format!("{comp}MountComponents");
    let externs_iface = format!("{comp}MountExterns");
    let props_iface = format!("{comp}MountProps");
    let contract = collect_react_mount_contract(m);

    // 1. Typed per-mount Components interface (zero ComponentType<never> casts at call sites!).
    out.push_str(&format!("export interface {comps_iface} {{\n"));
    for (cname, bound_props) in &contract.components {
        let key = ts_prop_key(cname);
        if bound_props.is_empty() {
            out.push_str(&format!(
                "  readonly {key}: React.ComponentType<Record<string, never>>;\n"
            ));
        } else {
            let fields: Vec<String> = bound_props
                .iter()
                .map(|(pk, pty)| format!("readonly {}: {pty}", ts_prop_key(pk)))
                .collect();
            out.push_str(&format!(
                "  readonly {key}: React.ComponentType<{{ {} }}>;\n",
                fields.join("; ")
            ));
        }
    }
    out.push_str("}\n\n");

    // 2. Typed per-mount Externs interface when `extern` slots are used.
    let externs_prop_decl = if !contract.externs.is_empty() {
        out.push_str(&format!("export interface {externs_iface} {{\n"));
        for ex in &contract.externs {
            out.push_str(&format!(
                "  readonly {}: React.ComponentType<{{ readonly data?: unknown }}>;\n",
                ts_prop_key(ex)
            ));
        }
        out.push_str("}\n\n");
        format!("  readonly externs: {externs_iface};\n")
    } else {
        "  readonly externs?: PcmExternRegistry | undefined;\n".to_string()
    };

    // 3. Typed per-mount Props interface (controlled views/send/canAccept, pure & hook-free).
    out.push_str(&format!(
        "export interface {props_iface} {{\n\
  readonly views: Readonly<Record<string, unknown>>;\n\
  readonly send: (fact: string, payload?: Readonly<Record<string, unknown>>) => void;\n\
  readonly canAccept: (fact: string, key?: string | number) => boolean;\n\
  readonly components: {comps_iface};\n\
{externs_prop_decl}\
  readonly transforms?: PcmTransformRegistry | undefined;\n\
}}\n\n"
    ));

    // 4. Typed per-mount Machine handle contract & React-subscribed MachineMount wrapper.
    let is_multi_ctx = contract.contexts.len() > 1;
    if is_multi_ctx {
        let machines_iface = format!("{comp}MountMachines");
        out.push_str(&format!("export interface {machines_iface} {{\n"));
        for ctx in &contract.contexts {
            let hty = format_machine_handle_type(
                contract.views_by_ctx.get(ctx),
                contract.facts_by_ctx.get(ctx),
            );
            out.push_str(&format!("  readonly {}: {hty};\n", ts_prop_key(ctx)));
        }
        out.push_str("}\n\n");
        out.push_str(&format!(
            "export interface {comp}MachineMountProps {{\n\
  readonly machines: {machines_iface};\n\
  readonly components: {comps_iface};\n\
{externs_prop_decl}\
  readonly transforms?: PcmTransformRegistry | undefined;\n\
}}\n\n"
        ));
    } else {
        let primary = contract
            .contexts
            .first()
            .map(String::as_str)
            .unwrap_or(&m.primary_context);
        let machine_ty = format_machine_handle_type(
            contract.views_by_ctx.get(primary),
            contract.facts_by_ctx.get(primary),
        );
        out.push_str(&format!(
            "export type {comp}MountMachine = {machine_ty};\n\n\
export interface {comp}MachineMountProps {{\n\
  readonly machine: {comp}MountMachine;\n\
  readonly components: {comps_iface};\n\
{externs_prop_decl}\
  readonly transforms?: PcmTransformRegistry | undefined;\n\
}}\n\n"
        ));
    }

    // 5. Pure stateless `{Component}Mount` function.
    let externs_param = if !contract.externs.is_empty() {
        "externs"
    } else {
        "externs = {}"
    };
    out.push_str(&format!(
        "export function {fn_name}({{ views, send, canAccept, components, {externs_param}, transforms = {{}} }}: {props_iface}): React.ReactElement {{\n\
  void views;\n\
  void send;\n\
  void canAccept;\n\
  void externs;\n\
  void transforms;\n"
    ));
    let props_obj = emit_react_props_object(
        &m.props,
        &m.signals,
        &m.sub_mounts,
        &m.when_mounts,
        &m.match_mounts,
        &m.each_blocks,
        &m.extern_slots,
        None,
        None,
        "  ",
        0,
    );
    out.push_str(&format!(
        "  const props: Readonly<Record<string, unknown>> = {props_obj};\n\
  return _renderComp(components, {}, props);\n\
}}\n\n",
        js_str(&m.component)
    ));

    // 6. React-subscribed `{Component}MachineMount` component (compile-time machine + component pairing).
    let externs_pass = "externs, ";
    if is_multi_ctx {
        let primary = contract
            .contexts
            .first()
            .map(String::as_str)
            .unwrap_or(&m.primary_context);
        out.push_str(&format!(
            "export function {comp}MachineMount({{ machines, components, externs, transforms }}: {comp}MachineMountProps): React.ReactElement {{\n"
        ));
        for ctx in &contract.contexts {
            let key = ts_prop_key(ctx);
            out.push_str(&format!("  _usePcmSub(machines.{key});\n"));
        }
        out.push_str("  const _machineMap = machines as unknown as Readonly<Record<string, PcmMachineHandle<object, object>>>;\n");
        out.push_str("  const views: Record<string, unknown> = {\n");
        for ctx in &contract.contexts {
            let key = ts_prop_key(ctx);
            let vnames: Vec<String> = contract
                .views_by_ctx
                .get(ctx)
                .map(|s| s.iter().map(|v| js_str(v)).collect())
                .unwrap_or_default();
            out.push_str(&format!(
                "    {key}: _readMachineViews(machines.{key}, [{}]),\n",
                vnames.join(", ")
            ));
        }
        out.push_str("  };\n");
        // Also expose primary context views at top level when unqualified paths were used.
        if !primary.is_empty() && contract.has_unqualified_views {
            if let Some(pviews) = contract.views_by_ctx.get(primary) {
                if !pviews.is_empty() {
                    out.push_str(&format!(
                        "  Object.assign(views, views[{}] as Readonly<Record<string, unknown>>);\n",
                        js_str(primary)
                    ));
                }
            }
        }
        let primary_key = ts_prop_key(primary);
        out.push_str(&format!(
            "  const _resolveCtx = (fact: string): readonly [PcmMachineHandle<object, object>, string] => {{\n\
    const dot = fact.indexOf(\".\");\n\
    if (dot > 0) {{\n\
      const c = fact.slice(0, dot);\n\
      const m = _machineMap[c];\n\
      if (m) return [m, fact.slice(dot + 1)];\n\
    }}\n\
    return [machines.{primary_key}, fact];\n\
  }};\n\
  const send = (fact: string, payload?: Readonly<Record<string, unknown>>): void => {{\n\
    const [m, name] = _resolveCtx(fact);\n\
    _dispatchMachine(m, name, payload);\n\
  }};\n\
  const canAccept = (fact: string, key?: string | number): boolean => {{\n\
    const [m, name] = _resolveCtx(fact);\n\
    return m.canAccept(name, key);\n\
  }};\n\
  return React.createElement({fn_name}, {{ views, send, canAccept, components, {externs_pass}transforms }});\n\
}}\n\n"
        ));
    } else {
        let primary = contract
            .contexts
            .first()
            .map(String::as_str)
            .unwrap_or(&m.primary_context);
        let vnames: Vec<String> = contract
            .views_by_ctx
            .get(primary)
            .map(|s| s.iter().map(|v| js_str(v)).collect())
            .unwrap_or_default();
        let has_prefixed = contract.ctx_prefixed_views.contains(primary);
        let prefix_strip = if primary.is_empty() {
            "fact".to_string()
        } else {
            let pfx = format!("{primary}.");
            format!(
                "fact.startsWith({}) ? fact.slice({}) : fact",
                js_str(&pfx),
                pfx.len()
            )
        };
        out.push_str(&format!(
            "export function {comp}MachineMount({{ machine, components, externs, transforms }}: {comp}MachineMountProps): React.ReactElement {{\n\
  _usePcmSub(machine);\n\
  const _flatViews = _readMachineViews(machine, [{}]);\n",
            vnames.join(", ")
        ));
        if has_prefixed && !primary.is_empty() {
            out.push_str(&format!(
                "  const views: Readonly<Record<string, unknown>> = {{ ..._flatViews, {}: _flatViews }};\n",
                ts_prop_key(primary)
            ));
        } else {
            out.push_str("  const views = _flatViews;\n");
        }
        out.push_str(&format!(
            "  const send = (fact: string, payload?: Readonly<Record<string, unknown>>): void => {{\n\
    _dispatchMachine(machine, {prefix_strip}, payload);\n\
  }};\n\
  const canAccept = (fact: string, key?: string | number): boolean => machine.canAccept({prefix_strip}, key);\n\
  return React.createElement({fn_name}, {{ views, send, canAccept, components, {externs_pass}transforms }});\n\
}}\n\n"
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_react_props_object(
    props: &[ResolvedPropBind],
    signals: &[ResolvedSignalBind],
    sub_mounts: &[ResolvedMount],
    when_mounts: &[ResolvedWhenMount],
    match_mounts: &[ResolvedMatchMount],
    each_blocks: &[ResolvedEach],
    extern_slots: &[ResolvedExternSlot],
    scope_var: Option<&str>,
    row_key_var: Option<&str>,
    indent: &str,
    depth: usize,
) -> String {
    let mut gate_by_disabled_prop: BTreeMap<String, Vec<(String, Option<String>)>> = BTreeMap::new();
    for s in signals {
        if s.auto_disable {
            let key = format!("{}Disabled", s.signal);
            let accept_key = signal_accept_key_expr(s, scope_var, row_key_var);
            let pair = (s.send.clone(), accept_key);
            let entry = gate_by_disabled_prop.entry(key).or_default();
            if !entry.iter().any(|x| x == &pair) {
                entry.push(pair);
            }
        }
    }

    let mut lines: Vec<String> = Vec::new();
    let mut merged_disabled: BTreeSet<String> = BTreeSet::new();
    let inner = format!("{indent}  ");

    for p in props {
        let base_expr = prop_value_expr(p, scope_var);
        if let Some(sends) = gate_by_disabled_prop.get(&p.prop) {
            merged_disabled.insert(p.prop.clone());
            let gate = gate_expr_with_keys(sends, "canAccept");
            lines.push(format!(
                "{inner}{}: Boolean({base_expr}) || ({gate}),",
                p.prop
            ));
        } else {
            lines.push(format!("{inner}{}: {base_expr},", p.prop));
        }
    }

    for s in signals {
        let mut param_map = BTreeMap::new();
        let params_sig: Vec<String> = s
            .signal_params
            .iter()
            .enumerate()
            .map(|(pi, p)| {
                let hygienic = format!("_p{pi}");
                param_map.insert(p.clone(), hygienic.clone());
                format!("{hygienic}?: unknown")
            })
            .collect();
        let send_call =
            match payload_object_expr(&s.payload_fields, scope_var, None, Some(&param_map)) {
                Some(payload) => format!("send({}, {payload})", js_str(&s.send)),
                None => format!("send({})", js_str(&s.send)),
            };
        lines.push(format!(
            "{inner}on{}: ({}) => {send_call},",
            cap_first(&s.signal),
            params_sig.join(", ")
        ));
    }

    for (disabled_prop, sends) in &gate_by_disabled_prop {
        if !merged_disabled.contains(disabled_prop) {
            let gate = gate_expr_with_keys(sends, "canAccept");
            lines.push(format!("{inner}{disabled_prop}: {gate},"));
        }
    }

    for sm in sub_mounts {
        let slot = sm.at_slot.as_deref().unwrap_or(&sm.component);
        let sub_props = emit_react_props_object(
            &sm.props,
            &sm.signals,
            &sm.sub_mounts,
            &sm.when_mounts,
            &sm.match_mounts,
            &sm.each_blocks,
            &sm.extern_slots,
            scope_var,
            row_key_var,
            &inner,
            depth,
        );
        lines.push(format!(
            "{inner}{slot}: _renderComp(components, {}, {sub_props}),",
            js_str(&sm.component)
        ));
    }

    for wm in when_mounts {
        let slot = wm.mount.at_slot.as_deref().unwrap_or(&wm.mount.component);
        let cond_expr = if let Some(neg) = wm.cond.strip_prefix('!') {
            format!("!Boolean({})", view_path_expr(neg, scope_var))
        } else {
            format!("Boolean({})", view_path_expr(&wm.cond, scope_var))
        };
        let sub_props = emit_react_props_object(
            &wm.mount.props,
            &wm.mount.signals,
            &wm.mount.sub_mounts,
            &wm.mount.when_mounts,
            &wm.mount.match_mounts,
            &wm.mount.each_blocks,
            &wm.mount.extern_slots,
            scope_var,
            row_key_var,
            &inner,
            depth,
        );
        lines.push(format!(
            "{inner}{slot}: ({cond_expr}) ? _renderComp(components, {}, {sub_props}) : null,",
            js_str(&wm.mount.component)
        ));
    }

    for mm in match_mounts {
        let disc_expr = view_path_expr(&mm.discriminant, scope_var);
        let mut branches = Vec::new();
        for arm in &mm.arms {
            let arm_props = emit_react_props_object(
                &arm.mount.props,
                &arm.mount.signals,
                &arm.mount.sub_mounts,
                &arm.mount.when_mounts,
                &arm.mount.match_mounts,
                &arm.mount.each_blocks,
                &arm.mount.extern_slots,
                scope_var,
                row_key_var,
                &inner,
                depth,
            );
            branches.push(format!(
                "{inner}    case {}: return _renderComp(components, {}, {arm_props});",
                js_str(&arm.variant),
                js_str(&arm.mount.component),
            ));
        }
        lines.push(format!(
            "{inner}{}: (() => {{\n\
{inner}  const _disc = _discriminant({disc_expr});\n\
{inner}  switch (_disc) {{\n\
{}\n\
{inner}    default: throw new Error(`pcm: unknown match variant \"${{_disc}}\" for slot {}`);\n\
{inner}  }}\n\
{inner}}})(),",
            mm.slot,
            branches.join("\n"),
            mm.slot
        ));
    }

    for (ei, each) in each_blocks.iter().enumerate() {
        let expr = emit_react_each_expr(each, scope_var, &inner, depth, ei);
        lines.push(format!("{inner}{}: {expr},", each.slot));
    }

    for ex in extern_slots {
        let data_expr = match &ex.from {
            Some(f) => apply_transforms_linear(view_path_expr(f, scope_var), &ex.transforms),
            None => "undefined".into(),
        };
        lines.push(format!(
            "{inner}{}: _renderExtern(externs, {}, {data_expr}),",
            ex.slot,
            js_str(&ex.adapter),
        ));
    }

    if lines.is_empty() {
        "{}".to_string()
    } else {
        format!("{{\n{}\n{indent}}}", lines.join("\n"))
    }
}

fn emit_react_each_expr(
    each: &ResolvedEach,
    parent_scope: Option<&str>,
    indent: &str,
    depth: usize,
    sibling_idx: usize,
) -> String {
    let col_expr = view_path_expr(&each.from, parent_scope);
    let item_var = format!("_item_{depth}_{sibling_idx}");
    let seen_var = format!("_seen_{depth}_{sibling_idx}");
    let key_var = format!("_key_{depth}_{sibling_idx}");
    let key_expr = format!(
        "_checkedKey({item_var}, {}, {}, {seen_var})",
        js_str(&each.key),
        js_str(&each.slot)
    );
    let inner = format!("{indent}  ");
    match &each.body {
        ResolvedEachBody::Inline {
            component,
            props,
            signals,
            sub_mounts,
            when_mounts,
            match_mounts,
            nested_each,
            extern_slots,
            ..
        } => {
            let comp_name = component.as_deref().unwrap_or(&each.slot);
            let child_props = emit_react_props_object(
                props,
                signals,
                sub_mounts,
                when_mounts,
                match_mounts,
                nested_each,
                extern_slots,
                Some(&item_var),
                Some(&key_var),
                &inner,
                depth + 1,
            );
            format!(
                "(() => {{ const _col = _asCollection({col_expr}, {}); const {seen_var} = new Set<string>(); return _col.map(({item_var}) => {{ const {key_var} = {key_expr}; return _renderComp(components, {}, {child_props}, {key_var}); }}); }})()",
                js_str(&each.slot),
                js_str(comp_name)
            )
        }
        ResolvedEachBody::Match { discriminant, arms } => {
            let mut branches = Vec::new();
            for arm in arms {
                let arm_props = emit_react_props_object(
                    &arm.props,
                    &arm.signals,
                    &arm.sub_mounts,
                    &arm.when_mounts,
                    &arm.match_mounts,
                    &arm.nested_each,
                    &arm.extern_slots,
                    Some(&item_var),
                    Some(&key_var),
                    &inner,
                    depth + 1,
                );
                branches.push(format!(
                    "{inner}  case {}: return _renderComp(components, {}, {arm_props}, {key_var});",
                    js_str(&arm.variant),
                    js_str(&arm.component),
                ));
            }
            format!(
                "(() => {{ const _col = _asCollection({col_expr}, {}); const {seen_var} = new Set<string>(); return _col.map(({item_var}) => {{\n\
{inner}const {key_var} = {key_expr};\n\
{inner}const _disc = _discriminant({item_var}[{}]);\n\
{inner}switch (_disc) {{\n\
{}\n\
{inner}  default: throw new Error(`pcm: unknown match variant \"${{_disc}}\" for slot {}`);\n\
{inner}}}\n\
{indent}}}); }})()",
                js_str(&each.slot),
                js_str(discriminant),
                branches.join("\n"),
                each.slot
            )
        }
    }
}

fn mounts_have_dom_children(mounts: &[ResolvedMount]) -> bool {
    mounts.iter().any(|m| {
        !m.sub_mounts.is_empty()
            || !m.when_mounts.is_empty()
            || !m.match_mounts.is_empty()
            || !m.each_blocks.is_empty()
    })
}

fn collect_mount_views(m: &ResolvedMount, out: &mut BTreeSet<String>) {
    let is_multi = m.qualify_runtime || m.machines.len() > 1;
    let record_path = |p: &str, out: &mut BTreeSet<String>| {
        let clean = p.trim_start_matches('!');
        if clean.starts_with("row.") || clean.starts_with("item.") {
            return;
        }
        let mut segs = clean.split('.');
        if is_multi {
            if let (Some(ctx), Some(view)) = (segs.next(), segs.next()) {
                out.insert(format!("{ctx}.{view}"));
            }
        } else if let Some(view) = segs.next() {
            if !view.is_empty() {
                out.insert(view.to_string());
            }
        }
    };
    #[allow(clippy::too_many_arguments)]
    fn walk_items(
        props: &[ResolvedPropBind],
        signals: &[ResolvedSignalBind],
        sub_mounts: &[ResolvedMount],
        when_mounts: &[ResolvedWhenMount],
        match_mounts: &[ResolvedMatchMount],
        each_blocks: &[ResolvedEach],
        extern_slots: &[ResolvedExternSlot],
        scroll_binds: &[ResolvedScrollBind],
        record: &dyn Fn(&str, &mut BTreeSet<String>),
        out: &mut BTreeSet<String>,
    ) {
        for p in props {
            record(&p.from, out);
        }
        for s in signals {
            for f in &s.payload_fields {
                if let ResolvedPayloadValue::Path(ref p) = f.value {
                    record(p, out);
                }
            }
        }
        for sm in sub_mounts {
            collect_mount_views(sm, out);
        }
        for wm in when_mounts {
            record(&wm.cond, out);
            collect_mount_views(&wm.mount, out);
        }
        for mm in match_mounts {
            record(&mm.discriminant, out);
            for arm in &mm.arms {
                collect_mount_views(&arm.mount, out);
            }
        }
        for each in each_blocks {
            record(&each.from, out);
            match &each.body {
                ResolvedEachBody::Inline {
                    props,
                    signals,
                    sub_mounts,
                    when_mounts,
                    match_mounts,
                    nested_each,
                    extern_slots,
                    scroll_binds,
                    ..
                } => walk_items(
                    props,
                    signals,
                    sub_mounts,
                    when_mounts,
                    match_mounts,
                    nested_each,
                    extern_slots,
                    scroll_binds,
                    record,
                    out,
                ),
                ResolvedEachBody::Match { arms, .. } => {
                    for arm in arms {
                        walk_items(
                            &arm.props,
                            &arm.signals,
                            &arm.sub_mounts,
                            &arm.when_mounts,
                            &arm.match_mounts,
                            &arm.nested_each,
                            &arm.extern_slots,
                            &arm.scroll_binds,
                            record,
                            out,
                        );
                    }
                }
            }
        }
        for ex in extern_slots {
            if let Some(ref f) = ex.from {
                record(f, out);
            }
        }
        for sb in scroll_binds {
            if let Some(ref p) = sb.scope {
                record(p, out);
            }
            if let Some(ref p) = sb.snap {
                record(p, out);
            }
            if let Some(ref p) = sb.smooth {
                record(p, out);
            }
            if let Some(ref p) = sb.anchor {
                record(p, out);
            }
            if let Some(ref p) = sb.reset {
                record(p, out);
            }
        }
    }
    walk_items(
        &m.props,
        &m.signals,
        &m.sub_mounts,
        &m.when_mounts,
        &m.match_mounts,
        &m.each_blocks,
        &m.extern_slots,
        &m.scroll_binds,
        &record_path,
        out,
    );
}

// ── Direct-DOM TS Codegen (Real `@dotwork/pc-dom` Reconciler) ───────────────

pub fn emit_dom_mounts(mounts: &[ResolvedMount]) -> String {
    emit_dom_mounts_with_runtime(mounts, None)
}

pub fn emit_dom_mounts_with_runtime(
    mounts: &[ResolvedMount],
    runtime_import: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str("// Auto-generated by `paperclip-mount` (.pcm) — Direct-DOM target.\n");
    out.push_str(
        "// Structurally compatible with `@dotwork/pc-dom` `PcDomHandle`, `SlotHandle`, and `FlushScheduler`.\n\n",
    );
    if let Some(spec) = runtime_import {
        let spec_lit = js_str(spec);
        out.push_str(&format!(
            "import {{\n\
  pcmGetPath as _getPath,\n\
  pcmApplyTransforms as _applyTransforms,\n\
  pcmSafeUrl as _safeUrl,\n\
  pcmAsCollection as _asCollection,\n\
  pcmCheckedKey as _checkedKey,\n\
  pcmDiscriminant as _discriminant,\n\
  pcmReadPayloadField as _readPayloadField,\n\
  pcmCreateDomComp as _createDomComp,\n\
  pcmCreateDomExtern as _createDomExtern,\n\
  pcmFocusAutofocus as _focusAutofocus,\n\
  pcmScrollNearest as _scrollNearest,\n\
  pcmIsSelected as _isSelected,\n\
  pcmCommitSlot as _commitSlot,\n\
  pcmCommitSlotList as _commitSlotList,\n\
  pcmClearSlot as _clearSlot,\n\
  pcmCreateVirtualList as _createVirtualList,\n\
  pcmCreateScrollport as _createScrollport,\n\
  type PcmTransformFn,\n\
  type PcmTransformRegistry,\n\
  type PcmDomSlot,\n\
  type PcmDomHandle,\n\
  type PcmDomExternHandle,\n\
  type PcmDomFlushTask,\n\
  type PcmDomScheduler,\n\
  type PcmDomComponentFactory,\n\
  type PcmDomExternFactory,\n\
  type PcmDomRuntime,\n\
  type PcmDomVirtualList,\n\
  type PcmDomScrollport,\n\
}} from {spec_lit};\n\
export type {{\n\
  PcmTransformFn,\n\
  PcmTransformRegistry,\n\
  PcmDomSlot,\n\
  PcmDomHandle,\n\
  PcmDomExternHandle,\n\
  PcmDomFlushTask,\n\
  PcmDomScheduler,\n\
  PcmDomComponentFactory,\n\
  PcmDomExternFactory,\n\
  PcmDomRuntime,\n\
  PcmDomVirtualList,\n\
  PcmDomScrollport,\n\
}};\n\n"
        ));
        if mounts_have_dom_children(mounts) {
            out.push_str(
                "interface _PcmChildInstance {\n\
  readonly variant: string;\n\
  readonly handle: PcmDomHandle;\n\
  sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void;\n\
  dispose(): void;\n\
}\n\n",
            );
        }
        out.push_str(
            "void _getPath;\n\
void _applyTransforms;\n\
void _safeUrl;\n\
void _asCollection;\n\
void _checkedKey;\n\
void _discriminant;\n\
void _readPayloadField;\n\
void _createDomComp;\n\
void _createDomExtern;\n\
void _focusAutofocus;\n\
void _scrollNearest;\n\
void _isSelected;\n\
void _commitSlot;\n\
void _commitSlotList;\n\
void _clearSlot;\n\
void _createVirtualList;\n\
void _createScrollport;\n\n",
        );
    } else {
        emit_shared_helpers(&mut out);
        out.push_str(
            "export interface PcmDomSlot {\n\
  readonly start?: unknown;\n\
  readonly end?: unknown;\n\
  readonly parent?: unknown;\n\
  readonly soleChild?: boolean;\n\
  set(value: unknown): void;\n\
  clear(): void;\n\
  clearRaw?(): void;\n\
}\n\n\
export interface PcmDomHandle {\n\
  readonly root: unknown;\n\
  readonly slots?: Readonly<Record<string, PcmDomSlot>>;\n\
  readonly slotGaps?: Readonly<Record<string, number>>;\n\
  update(patch: Readonly<Record<string, unknown>>): void;\n\
  destroy(): void;\n\
  onSignal?(signal: string, handler: (payload?: unknown) => void): () => void;\n\
  setSignalDisabled?(signal: string, disabled: boolean): void;\n\
}\n\n\
export interface PcmDomExternHandle {\n\
  readonly root: unknown;\n\
  update(data: unknown): void;\n\
  destroy(): void;\n\
}\n\n\
export interface PcmDomFlushTask {\n\
  readonly depth: number;\n\
  alive: boolean;\n\
  flush(): void;\n\
}\n\n\
export interface PcmDomScheduler {\n\
  schedule(task: PcmDomFlushTask): void;\n\
  flushSync(): void;\n\
}\n\n\
export interface PcmDomComponentFactory {\n\
  (): PcmDomHandle;\n\
  readonly intrinsicHeight?: number;\n\
  readonly slotGaps?: Readonly<Record<string, number>>;\n\
}\n\
export type PcmDomExternFactory = (data: unknown) => PcmDomExternHandle;\n\n\
export interface PcmDomVirtualList {\n\
  sync(views: Readonly<Record<string, unknown>>, col: ReadonlyArray<Readonly<Record<string, unknown>>>, patch: Record<string, unknown>): void;\n\
  destroy(): void;\n\
}\n\n\
export interface PcmDomRuntime {\n\
  getViews(): Readonly<Record<string, unknown>>;\n\
  send(fact: string, payload?: Readonly<Record<string, unknown>>): void;\n\
  canAccept(fact: string): boolean;\n\
  subscribe(listener: () => void): () => void;\n\
  subscribeView?(view: string, listener: () => void): () => void;\n\
  readonly scheduler?: PcmDomScheduler;\n\
  readonly components?: Readonly<Record<string, PcmDomComponentFactory>>;\n\
  readonly externs?: Readonly<Record<string, PcmDomExternFactory>>;\n\
  readonly transforms?: PcmTransformRegistry;\n\
}\n\n",
        );
        if mounts_have_dom_children(mounts) {
            out.push_str(
                "interface _PcmChildInstance {\n\
  readonly variant: string;\n\
  readonly handle: PcmDomHandle;\n\
  sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void;\n\
  dispose(): void;\n\
}\n\n",
            );
        }
        out.push_str(
            "interface _DomNodeLike {\n\
  readonly parentNode?: unknown;\n\
  readonly nextSibling?: unknown;\n\
  getAttribute?(name: string): string | null;\n\
  hasAttribute?(name: string): boolean;\n\
  querySelector?(sel: string): unknown;\n\
  focus?(): void;\n\
  select?(): void;\n\
  scrollIntoView?(opts?: Readonly<Record<string, unknown>>): void;\n\
  readonly isConnected?: boolean;\n\
}\n\n\
interface _DomParentLike {\n\
  insertBefore(node: unknown, ref: unknown): unknown;\n\
}\n\n\
function _readPayloadField(payload: unknown, key: string): unknown {\n\
  if (payload !== null && typeof payload === \"object\") {\n\
    return (payload as Readonly<Record<string, unknown>>)[key];\n\
  }\n\
  return payload;\n\
}\n\n\
function _createDomComp(rt: PcmDomRuntime, name: string): PcmDomHandle {\n\
  const factory = rt.components?.[name];\n\
  if (typeof factory !== \"function\") {\n\
    throw new Error(`pcm: missing registered DOM component factory \"${name}\"`);\n\
  }\n\
  return factory();\n\
}\n\n\
function _createDomExtern(rt: PcmDomRuntime, adapter: string, data: unknown): PcmDomExternHandle {\n\
  const factory = rt.externs?.[adapter];\n\
  if (typeof factory !== \"function\") {\n\
    throw new Error(`pcm: missing registered DOM extern adapter \"${adapter}\"`);\n\
  }\n\
  return factory(data);\n\
}\n\n\
function _focusAutofocus(root: unknown): boolean {\n\
  const n = root as _DomNodeLike | null | undefined;\n\
  if (!n) return false;\n\
  const target = (n.hasAttribute?.(\"autofocus\") ? n : n.querySelector?.(\"[autofocus]\")) as _DomNodeLike | null | undefined;\n\
  if (target && typeof target.focus === \"function\") {\n\
    target.focus();\n\
    if (typeof target.select === \"function\") target.select();\n\
    return true;\n\
  }\n\
  return false;\n\
}\n\n\
function _scrollNearest(root: unknown): void {\n\
  const n = root as _DomNodeLike | null | undefined;\n\
  if (!n || typeof n.scrollIntoView !== \"function\") return;\n\
  if (n.isConnected === false) {\n\
    queueMicrotask(() => {\n\
      if (n.isConnected) n.scrollIntoView?.({ block: \"nearest\", inline: \"nearest\" });\n\
    });\n\
    return;\n\
  }\n\
  n.scrollIntoView({ block: \"nearest\", inline: \"nearest\" });\n\
}\n\n\
function _isSelected(root: unknown): boolean {\n\
  const n = root as _DomNodeLike | null | undefined;\n\
  return n?.getAttribute?.(\"aria-selected\") === \"true\";\n\
}\n\n\
function _commitSlot(handle: PcmDomHandle, slot: string, value: unknown, patch: Record<string, unknown>, changed = true): void {\n\
  const sh = handle.slots?.[slot];\n\
  if (sh) {\n\
    if (!changed) return;\n\
    if (value === null || value === undefined || (Array.isArray(value) && value.length === 0)) {\n\
      sh.clear();\n\
    } else {\n\
      sh.set(value);\n\
    }\n\
  } else {\n\
    patch[slot] = value;\n\
  }\n\
}\n\n\
function _commitSlotList(\n\
  handle: PcmDomHandle,\n\
  slot: string,\n\
  roots: readonly unknown[],\n\
  patch: Record<string, unknown>,\n\
  wasMounted: boolean,\n\
): boolean {\n\
  const sh = handle.slots?.[slot];\n\
  if (!sh) {\n\
    patch[slot] = roots;\n\
    return roots.length > 0;\n\
  }\n\
  if (roots.length === 0) {\n\
    sh.clear();\n\
    return false;\n\
  }\n\
  const parent = sh.parent as _DomParentLike | null | undefined;\n\
  if (parent && typeof parent.insertBefore === \"function\" && sh.end && typeof sh.clearRaw === \"function\") {\n\
    if (!wasMounted) {\n\
      sh.clearRaw();\n\
    }\n\
    let anchor: unknown = sh.end;\n\
    for (let i = roots.length - 1; i >= 0; i -= 1) {\n\
      const node = roots[i] as _DomNodeLike;\n\
      if (node.parentNode !== parent || node.nextSibling !== anchor) {\n\
        parent.insertBefore(node, anchor);\n\
      }\n\
      anchor = node;\n\
    }\n\
    return true;\n\
  }\n\
  sh.set(roots);\n\
  return true;\n\
}\n\n\
function _clearSlot(handle: PcmDomHandle, slot: string): void {\n\
  const sh = handle.slots?.[slot];\n\
  if (sh) sh.clear();\n\
}\n\n\
export interface PcmDomScrollport {\n\
  sync(input: Readonly<Record<string, unknown>>): void;\n\
  destroy(): void;\n\
}\n\n\
function _createScrollport(\n\
  _handle: PcmDomHandle,\n\
  _slot: string,\n\
  _rt: PcmDomRuntime,\n\
  _opts: Readonly<Record<string, unknown>>,\n\
): PcmDomScrollport {\n\
  return { sync() {}, destroy() {} };\n\
}\n\n\
function _createVirtualList(\n\
  handle: PcmDomHandle,\n\
  slot: string,\n\
  opts: {\n\
    readonly keyField: string;\n\
    readonly tagOf: (row: Readonly<Record<string, unknown>>) => string;\n\
    readonly compOf: (tag: string) => string;\n\
    readonly isPinned?: (row: Readonly<Record<string, unknown>>, tag: string) => boolean;\n\
    readonly createRow: (row: Readonly<Record<string, unknown>>, tag: string) => { readonly variant: string; readonly handle: PcmDomHandle; sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void; dispose(): void };\n\
    readonly rt: PcmDomRuntime;\n\
  },\n\
): PcmDomVirtualList {\n\
  const list = new Map<string, { readonly variant: string; readonly handle: PcmDomHandle; sync(views: Readonly<Record<string, unknown>>, item?: Readonly<Record<string, unknown>>): void; dispose(): void }>();\n\
  let mounted = false;\n\
  return {\n\
    sync(views, col, patch) {\n\
      const seen = new Set<string>();\n\
      const roots: unknown[] = [];\n\
      const newRoots: unknown[] = [];\n\
      let scrollRoot: unknown = null;\n\
      for (let i = 0; i < col.length; i += 1) {\n\
        const row = col[i];\n\
        const key = _checkedKey(row, opts.keyField, slot, seen);\n\
        const tag = opts.tagOf(row);\n\
        let entry = list.get(key);\n\
        if (entry && entry.variant !== tag) {\n\
          entry.dispose();\n\
          list.delete(key);\n\
          entry = undefined;\n\
        }\n\
        if (!entry) {\n\
          entry = opts.createRow(row, tag);\n\
          try {\n\
            entry.sync(views, row);\n\
          } catch (_err) {\n\
            entry.dispose();\n\
            throw _err;\n\
          }\n\
          list.set(key, entry);\n\
          newRoots.push(entry.handle.root);\n\
          if (!scrollRoot && _isSelected(entry.handle.root)) scrollRoot = entry.handle.root;\n\
        } else {\n\
          const wasSel = _isSelected(entry.handle.root);\n\
          entry.sync(views, row);\n\
          if (!wasSel && !scrollRoot && _isSelected(entry.handle.root)) scrollRoot = entry.handle.root;\n\
        }\n\
        roots.push(entry.handle.root);\n\
      }\n\
      for (const [oldKey, oldEntry] of Array.from(list.entries())) {\n\
        if (!seen.has(oldKey)) {\n\
          oldEntry.dispose();\n\
          list.delete(oldKey);\n\
        }\n\
      }\n\
      mounted = _commitSlotList(handle, slot, roots, patch, mounted);\n\
      for (let i = 0; i < newRoots.length; i += 1) {\n\
        if (_focusAutofocus(newRoots[i])) break;\n\
      }\n\
      if (scrollRoot) _scrollNearest(scrollRoot);\n\
    },\n\
    destroy() {\n\
      for (const entry of list.values()) entry.dispose();\n\
      list.clear();\n\
      mounted = false;\n\
      _clearSlot(handle, slot);\n\
    },\n\
  };\n\
}\n\n\
void _getPath;\n\
void _applyTransforms;\n\
void _safeUrl;\n\
void _asCollection;\n\
void _checkedKey;\n\
void _discriminant;\n\
void _readPayloadField;\n\
void _createDomComp;\n\
void _createDomExtern;\n\
void _focusAutofocus;\n\
void _scrollNearest;\n\
void _isSelected;\n\
void _commitSlot;\n\
void _commitSlotList;\n\
void _clearSlot;\n\
void _createVirtualList;\n\
void _createScrollport;\n\n",
        );
    }

    let mut next_id = 0usize;
    for m in mounts {
        emit_dom_mount_fn(&mut out, m, &mut next_id);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_dom_binder_fn(
    out: &mut String,
    fn_name: &str,
    props: &[ResolvedPropBind],
    signals: &[ResolvedSignalBind],
    sub_mounts: &[ResolvedMount],
    when_mounts: &[ResolvedWhenMount],
    match_mounts: &[ResolvedMatchMount],
    each_blocks: &[ResolvedEach],
    extern_slots: &[ResolvedExternSlot],
    scroll_binds: &[ResolvedScrollBind],
    is_row_scoped: bool,
    next_id: &mut usize,
) {
    // Emit nested child binder functions first (post-order) so every helper is declared cleanly.
    let mut sub_binder_names: Vec<String> = Vec::new();
    for sm in sub_mounts {
        *next_id += 1;
        let child_fn = format!("_bind_{}_{}", sm.component, *next_id);
        emit_dom_binder_fn(
            out,
            &child_fn,
            &sm.props,
            &sm.signals,
            &sm.sub_mounts,
            &sm.when_mounts,
            &sm.match_mounts,
            &sm.each_blocks,
            &sm.extern_slots,
            &sm.scroll_binds,
            is_row_scoped,
            next_id,
        );
        sub_binder_names.push(child_fn);
    }

    let mut when_binder_names: Vec<String> = Vec::new();
    for wm in when_mounts {
        *next_id += 1;
        let child_fn = format!("_bind_{}_{}", wm.mount.component, *next_id);
        emit_dom_binder_fn(
            out,
            &child_fn,
            &wm.mount.props,
            &wm.mount.signals,
            &wm.mount.sub_mounts,
            &wm.mount.when_mounts,
            &wm.mount.match_mounts,
            &wm.mount.each_blocks,
            &wm.mount.extern_slots,
            &wm.mount.scroll_binds,
            is_row_scoped,
            next_id,
        );
        when_binder_names.push(child_fn);
    }

    let mut match_binder_names: Vec<Vec<(String, String, String)>> = Vec::new();
    for mm in match_mounts {
        let mut arm_fns = Vec::new();
        for arm in &mm.arms {
            *next_id += 1;
            let child_fn = format!("_bind_{}_{}", arm.mount.component, *next_id);
            emit_dom_binder_fn(
                out,
                &child_fn,
                &arm.mount.props,
                &arm.mount.signals,
                &arm.mount.sub_mounts,
                &arm.mount.when_mounts,
                &arm.mount.match_mounts,
                &arm.mount.each_blocks,
                &arm.mount.extern_slots,
                &arm.mount.scroll_binds,
                is_row_scoped,
                next_id,
            );
            arm_fns.push((arm.variant.clone(), arm.mount.component.clone(), child_fn));
        }
        match_binder_names.push(arm_fns);
    }

    let mut each_child_binders: Vec<Vec<(String, String, String)>> = Vec::new();
    for each in each_blocks {
        let mut arm_fns = Vec::new();
        match &each.body {
            ResolvedEachBody::Inline {
                component,
                props: rprops,
                signals: rsignals,
                sub_mounts: rsubs,
                when_mounts: rwhens,
                match_mounts: rmatches,
                nested_each: rnested,
                extern_slots: rexterns,
                scroll_binds: rscrolls,
            } => {
                let comp = component.as_deref().unwrap_or(&each.slot).to_string();
                *next_id += 1;
                let child_fn = format!("_bind_{}_{}", comp, *next_id);
                emit_dom_binder_fn(
                    out, &child_fn, rprops, rsignals, rsubs, rwhens, rmatches, rnested, rexterns,
                    rscrolls, true, next_id,
                );
                arm_fns.push(("*".to_string(), comp, child_fn));
            }
            ResolvedEachBody::Match { arms, .. } => {
                for arm in arms {
                    *next_id += 1;
                    let child_fn = format!("_bind_{}_{}", arm.component, *next_id);
                    emit_dom_binder_fn(
                        out,
                        &child_fn,
                        &arm.props,
                        &arm.signals,
                        &arm.sub_mounts,
                        &arm.when_mounts,
                        &arm.match_mounts,
                        &arm.nested_each,
                        &arm.extern_slots,
                        &arm.scroll_binds,
                        true,
                        next_id,
                    );
                    arm_fns.push((arm.variant.clone(), arm.component.clone(), child_fn));
                }
            }
        }
        each_child_binders.push(arm_fns);
    }

    let scope_var = if is_row_scoped {
        Some("_curItem")
    } else {
        None
    };
    let item_param = if is_row_scoped {
        ", item?: Readonly<Record<string, unknown>>"
    } else {
        ""
    };

    out.push_str(&format!(
        "function {fn_name}(handle: PcmDomHandle, rt: PcmDomRuntime, destroyRootOnDispose: boolean): {{\n\
  sync(views: Readonly<Record<string, unknown>>{item_param}): void;\n\
  teardown(): void;\n\
  dispose(): void;\n\
}} {{\n\
  const transforms: PcmTransformRegistry = rt.transforms ?? {{}};\n\
  void transforms;\n\
  const cleanups: Array<() => void> = [];\n\
  let tornDown = false;\n"
    ));
    if is_row_scoped {
        out.push_str("  let _curItem: Readonly<Record<string, unknown>> = {};\n  void _curItem;\n");
    }

    // Slot controllers for `mount`, `when`, `match`, `each`, and `extern`
    for (si, sm) in sub_mounts.iter().enumerate() {
        let slot = sm.at_slot.as_deref().unwrap_or(&sm.component);
        out.push_str(&format!(
            "  let _sub_{si}: _PcmChildInstance | null = null;\n\
  cleanups.push(() => {{\n\
    if (_sub_{si}) {{\n\
      _sub_{si}.dispose();\n\
      _sub_{si} = null;\n\
    }}\n\
    _clearSlot(handle, {});\n\
  }});\n",
            js_str(slot)
        ));
    }

    for (wi, wm) in when_mounts.iter().enumerate() {
        let slot = wm.mount.at_slot.as_deref().unwrap_or(&wm.mount.component);
        out.push_str(&format!(
            "  let _when_{wi}: _PcmChildInstance | null = null;\n\
  cleanups.push(() => {{\n\
    if (_when_{wi}) {{\n\
      _when_{wi}.dispose();\n\
      _when_{wi} = null;\n\
    }}\n\
    _clearSlot(handle, {});\n\
  }});\n",
            js_str(slot)
        ));
    }

    for (mi, mm) in match_mounts.iter().enumerate() {
        out.push_str(&format!(
            "  let _match_{mi}: _PcmChildInstance | null = null;\n\
  cleanups.push(() => {{\n\
    if (_match_{mi}) {{\n\
      _match_{mi}.dispose();\n\
      _match_{mi} = null;\n\
    }}\n\
    _clearSlot(handle, {});\n\
  }});\n",
            js_str(&mm.slot)
        ));
    }

    for (ei, each) in each_blocks.iter().enumerate() {
        if each.is_virtual {
            let arm_fns = &each_child_binders[ei];
            out.push_str(&format!(
                "  const _vlist_{ei}: PcmDomVirtualList = _createVirtualList(handle, {}, {{\n\
    keyField: {},\n",
                js_str(&each.slot),
                js_str(&each.key),
            ));
            match &each.body {
                ResolvedEachBody::Inline { .. } => {
                    let (_, ref comp_name, ref child_fn) = arm_fns[0];
                    out.push_str(&format!(
                        "    tagOf: () => {},\n\
    compOf: () => {},\n\
    createRow: (_row, _tag) => {{\n\
      const _ch = _createDomComp(rt, {});\n\
      const _bound = {child_fn}(_ch, rt, true);\n\
      return {{ variant: _tag, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
    }},\n",
                        js_str(comp_name),
                        js_str(comp_name),
                        js_str(comp_name),
                    ));
                }
                ResolvedEachBody::Match { discriminant, .. } => {
                    out.push_str(&format!(
                        "    tagOf: (_row) => _discriminant(_row[{}]),\n\
    compOf: (_tag) => {{\n\
      switch (_tag) {{\n",
                        js_str(discriminant)
                    ));
                    for (variant, comp_name, _) in arm_fns {
                        out.push_str(&format!(
                            "        case {}: return {};\n",
                            js_str(variant),
                            js_str(comp_name),
                        ));
                    }
                    out.push_str("        default: return \"\";\n      }\n    },\n");
                    if !each.pin_variants.is_empty() {
                        let pin_cond = each
                            .pin_variants
                            .iter()
                            .map(|v| format!("_tag === {}", js_str(v)))
                            .collect::<Vec<_>>()
                            .join(" || ");
                        out.push_str(&format!("    isPinned: (_row, _tag) => {pin_cond},\n"));
                    }
                    out.push_str("    createRow: (_row, _tag) => {\n      switch (_tag) {\n");
                    for (variant, comp_name, child_fn) in arm_fns {
                        out.push_str(&format!(
                            "        case {}: {{\n\
          const _ch = _createDomComp(rt, {});\n\
          const _bound = {child_fn}(_ch, rt, true);\n\
          return {{ variant: _tag, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
        }}\n",
                            js_str(variant),
                            js_str(comp_name),
                        ));
                    }
                    out.push_str(&format!(
                        "        default:\n\
          throw new Error(`pcm: unknown match variant \"${{_tag}}\" for slot {}`);\n\
      }}\n\
    }},\n",
                        each.slot
                    ));
                }
            }
            out.push_str(&format!(
                "    rt,\n\
  }});\n\
  cleanups.push(() => {{\n\
    _vlist_{ei}.destroy();\n\
  }});\n"
            ));
        } else {
            out.push_str(&format!(
                "  const _list_{ei} = new Map<string, _PcmChildInstance>();\n\
  let _list_{ei}_mounted = false;\n\
  cleanups.push(() => {{\n\
    for (const entry of _list_{ei}.values()) {{\n\
      entry.dispose();\n\
    }}\n\
    _list_{ei}.clear();\n\
    _list_{ei}_mounted = false;\n\
    _clearSlot(handle, {});\n\
  }});\n",
                js_str(&each.slot)
            ));
        }
    }

    for (xi, ex) in extern_slots.iter().enumerate() {
        out.push_str(&format!(
            "  let _ext_{xi}: PcmDomExternHandle | null = null;\n\
  let _ext_{xi}_prev: unknown = undefined;\n\
  cleanups.push(() => {{\n\
    if (_ext_{xi}) {{\n\
      _ext_{xi}.destroy();\n\
      _ext_{xi} = null;\n\
    }}\n\
    _ext_{xi}_prev = undefined;\n\
    _clearSlot(handle, {});\n\
  }});\n",
            js_str(&ex.slot)
        ));
    }

    for (si, sb) in scroll_binds.iter().enumerate() {
        let mut opts_parts = Vec::new();
        if let Some(ref p) = sb.pin {
            opts_parts.push(format!("pin: {}", js_str(p)));
        }
        if let Some(ref r) = sb.reveal {
            opts_parts.push(format!("reveal: {}", js_str(r)));
        }
        if let Some(ref away_fact) = sb.on_away {
            opts_parts.push(format!(
                "onAway: (away: boolean) => rt.send({}, {{ away }})",
                js_str(away_fact)
            ));
        }
        let opts_obj = format!("{{ {} }}", opts_parts.join(", "));
        out.push_str(&format!(
            "  let _scroll_{si}: PcmDomScrollport | null = null;\n\
  let _scroll_{si}_col: unknown = undefined;\n\
  const _ensure_scroll_{si} = (): PcmDomScrollport => {{\n\
    if (!_scroll_{si}) {{\n\
      _scroll_{si} = _createScrollport(handle, {}, rt, {opts_obj});\n\
      cleanups.push(() => {{\n\
        if (_scroll_{si}) {{\n\
          _scroll_{si}.destroy();\n\
          _scroll_{si} = null;\n\
        }}\n\
      }});\n\
    }}\n\
    return _scroll_{si};\n\
  }};\n",
            js_str(&sb.slot),
        ));
    }

    out.push_str(
        "  const teardown = (): void => {\n\
    if (tornDown) return;\n\
    tornDown = true;\n\
    for (let i = cleanups.length - 1; i >= 0; i -= 1) {\n\
      try { cleanups[i](); } catch { /* ensure all cleanups run */ }\n\
    }\n\
    cleanups.length = 0;\n\
  };\n\
  const dispose = (): void => {\n\
    teardown();\n\
    if (destroyRootOnDispose) handle.destroy();\n\
  };\n",
    );

    // Wire `onSignal` listeners inside a transactional rollback block so if ANY registration
    // throws, all previously registered listeners are immediately unsubscribed AND the owned
    // handle is destroyed (preventing native DOM listener and child-handle leaks!).
    if !signals.is_empty() {
        out.push_str("  if (handle.onSignal) {\n    try {\n");
        for s in signals {
            let uses_payload = s
                .payload_fields
                .iter()
                .any(|f| matches!(f.value, ResolvedPayloadValue::SignalParam(_)));
            let param = if uses_payload { "(payload)" } else { "()" };
            let send_call =
                match payload_object_expr(&s.payload_fields, scope_var, Some("payload"), None) {
                    Some(payload) => format!(
                        "{{ const views = rt.getViews(); void views; rt.send({}, {payload}); }}",
                        js_str(&s.send)
                    ),
                    None => format!("rt.send({})", js_str(&s.send)),
                };
            out.push_str(&format!(
                "      cleanups.push(handle.onSignal({}, {param} => {send_call}));\n",
                js_str(&s.signal),
            ));
        }
        out.push_str("    } catch (_err) {\n      dispose();\n      throw _err;\n    }\n  }\n");
    }

    // Build `sync(views, item?)`
    let mut gate_by_disabled_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut gate_by_signal: Vec<(String, String, Vec<String>)> = Vec::new();
    for s in signals {
        if s.auto_disable {
            let key = format!("{}Disabled", s.signal);
            let entry = gate_by_disabled_prop.entry(key.clone()).or_default();
            if !entry.iter().any(|x| x == &s.send) {
                entry.push(s.send.clone());
            }
            gate_by_signal.push((s.signal.clone(), key, vec![s.send.clone()]));
        }
    }

    out.push_str(&format!(
        "  const sync = (views: Readonly<Record<string, unknown>>{item_param}): void => {{\n\
    void views;\n"
    ));
    if is_row_scoped {
        out.push_str("    _curItem = item ?? {};\n");
    }
    out.push_str("    const patch: Record<string, unknown> = {};\n");

    let mut merged = BTreeSet::new();
    for p in props {
        let base_expr = prop_value_expr(p, scope_var);
        if let Some(sends) = gate_by_disabled_prop.get(&p.prop) {
            merged.insert(p.prop.clone());
            let gate = gate_expr(sends, "rt.canAccept");
            out.push_str(&format!(
                "    patch[{}] = Boolean({base_expr}) || ({gate});\n",
                js_str(&p.prop)
            ));
        } else {
            out.push_str(&format!("    patch[{}] = {base_expr};\n", js_str(&p.prop)));
        }
    }

    for (disabled_prop, sends) in &gate_by_disabled_prop {
        if !merged.contains(disabled_prop) {
            let gate = gate_expr(sends, "rt.canAccept");
            out.push_str(&format!("    patch[{}] = {gate};\n", js_str(disabled_prop)));
        }
    }

    // Apply real `handle.setSignalDisabled?.(signal, disabled)` on Paperclip DOM controls!
    for (sig_name, disabled_prop, _) in &gate_by_signal {
        out.push_str(&format!(
            "    handle.setSignalDisabled?.({}, Boolean(patch[{}]));\n",
            js_str(sig_name),
            js_str(disabled_prop)
        ));
    }

    // Reconcile unconditional nested `mount` slots
    for (si, sm) in sub_mounts.iter().enumerate() {
        let slot = sm.at_slot.as_deref().unwrap_or(&sm.component);
        let child_fn = &sub_binder_names[si];
        let sync_args = if is_row_scoped {
            "views, _curItem"
        } else {
            "views"
        };
        out.push_str(&format!(
            "    {{\n\
      let _mountedNow = false;\n\
      if (!_sub_{si}) {{\n\
        const _ch = _createDomComp(rt, {});\n\
        const _bound = {child_fn}(_ch, rt, true);\n\
        try {{\n\
          _bound.sync({sync_args});\n\
        }} catch (_err) {{\n\
          _bound.dispose();\n\
          throw _err;\n\
        }}\n\
        _sub_{si} = {{ variant: {}, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
        _mountedNow = true;\n\
      }} else {{\n\
        _sub_{si}.sync({sync_args});\n\
      }}\n\
      _commitSlot(handle, {}, _sub_{si}.handle.root, patch, _mountedNow);\n\
      if (_mountedNow) _focusAutofocus(_sub_{si}.handle.root);\n\
    }}\n",
            js_str(&sm.component),
            js_str(&sm.component),
            js_str(slot),
        ));
    }

    // Reconcile `when` child mounts (only commits slot on actual mount/unmount so focus & transitions survive!)
    for (wi, wm) in when_mounts.iter().enumerate() {
        let slot = wm.mount.at_slot.as_deref().unwrap_or(&wm.mount.component);
        let cond_expr = if let Some(neg) = wm.cond.strip_prefix('!') {
            format!("!Boolean({})", view_path_expr(neg, scope_var))
        } else {
            format!("Boolean({})", view_path_expr(&wm.cond, scope_var))
        };
        let child_fn = &when_binder_names[wi];
        let sync_args = if is_row_scoped {
            "views, _curItem"
        } else {
            "views"
        };
        out.push_str(&format!(
            "    if ({cond_expr}) {{\n\
      let _mountedNow = false;\n\
      if (!_when_{wi}) {{\n\
        const _ch = _createDomComp(rt, {});\n\
        const _bound = {child_fn}(_ch, rt, true);\n\
        try {{\n\
          _bound.sync({sync_args});\n\
        }} catch (_err) {{\n\
          _bound.dispose();\n\
          throw _err;\n\
        }}\n\
        _when_{wi} = {{ variant: {}, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
        _mountedNow = true;\n\
      }} else {{\n\
        _when_{wi}.sync({sync_args});\n\
      }}\n\
      _commitSlot(handle, {}, _when_{wi}.handle.root, patch, _mountedNow);\n\
      if (_mountedNow) _focusAutofocus(_when_{wi}.handle.root);\n\
    }} else if (_when_{wi}) {{\n\
      _when_{wi}.dispose();\n\
      _when_{wi} = null;\n\
      _commitSlot(handle, {}, null, patch, true);\n\
    }} else {{\n\
      _commitSlot(handle, {}, null, patch, false);\n\
    }}\n",
            js_str(&wm.mount.component),
            js_str(&wm.mount.component),
            js_str(slot),
            js_str(slot),
            js_str(slot),
        ));
    }

    // Reconcile `match` child mounts
    for (mi, mm) in match_mounts.iter().enumerate() {
        let disc_expr = view_path_expr(&mm.discriminant, scope_var);
        let arm_fns = &match_binder_names[mi];
        let sync_args = if is_row_scoped {
            "views, _curItem"
        } else {
            "views"
        };
        out.push_str(&format!(
            "    {{\n\
      const _disc = _discriminant({disc_expr});\n\
      let _mountedNow = false;\n\
      if (_match_{mi} && _match_{mi}.variant !== _disc) {{\n\
        _match_{mi}.dispose();\n\
        _match_{mi} = null;\n\
      }}\n\
      if (!_match_{mi}) {{\n\
        switch (_disc) {{\n"
        ));
        for (variant, comp_name, child_fn) in arm_fns {
            out.push_str(&format!(
                "          case {}: {{\n\
            const _ch = _createDomComp(rt, {});\n\
            const _bound = {child_fn}(_ch, rt, true);\n\
            try {{\n\
              _bound.sync({sync_args});\n\
            }} catch (_err) {{\n\
              _bound.dispose();\n\
              throw _err;\n\
            }}\n\
            _match_{mi} = {{ variant: _disc, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
            _mountedNow = true;\n\
            break;\n\
          }}\n",
                js_str(variant),
                js_str(comp_name),
            ));
        }
        out.push_str(&format!(
            "          default:\n\
            throw new Error(`pcm: unknown match variant \"${{_disc}}\" for slot {}`);\n\
        }}\n\
      }} else {{\n\
        _match_{mi}.sync({sync_args});\n\
      }}\n\
      _commitSlot(handle, {}, _match_{mi}.handle.root, patch, _mountedNow);\n\
      if (_mountedNow) _focusAutofocus(_match_{mi}.handle.root);\n\
    }}\n",
            mm.slot,
            js_str(&mm.slot),
        ));
    }

    // Reconcile `each` keyed child lists (virtualized or minimal DOM moves + autofocus + scrollIntoViewNearest!)
    for (ei, each) in each_blocks.iter().enumerate() {
        let col_expr = view_path_expr(&each.from, scope_var);
        if each.is_virtual {
            out.push_str(&format!(
                "    {{\n\
      const _col = _asCollection({col_expr}, {});\n\
      _vlist_{ei}.sync(views, _col, patch);\n\
    }}\n",
                js_str(&each.slot),
            ));
            continue;
        }
        let arm_fns = &each_child_binders[ei];
        out.push_str(&format!(
            "    {{\n\
      const _col = _asCollection({col_expr}, {});\n\
      const _seen = new Set<string>();\n\
      const _roots: unknown[] = [];\n\
      const _newRoots: unknown[] = [];\n\
      let _scrollRoot: unknown = null;\n\
      for (let _i = 0; _i < _col.length; _i += 1) {{\n\
        const _row = _col[_i];\n\
        const _key = _checkedKey(_row, {}, {}, _seen);\n",
            js_str(&each.slot),
            js_str(&each.key),
            js_str(&each.slot),
        ));
        match &each.body {
            ResolvedEachBody::Inline { .. } => {
                let (_, ref comp_name, ref child_fn) = arm_fns[0];
                out.push_str(&format!(
                    "        let _entry = _list_{ei}.get(_key);\n\
        if (!_entry) {{\n\
          const _ch = _createDomComp(rt, {});\n\
          const _bound = {child_fn}(_ch, rt, true);\n\
          try {{\n\
            _bound.sync(views, _row);\n\
          }} catch (_err) {{\n\
            _bound.dispose();\n\
            throw _err;\n\
          }}\n\
          _entry = {{ variant: {}, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
          _list_{ei}.set(_key, _entry);\n\
          _newRoots.push(_ch.root);\n\
          if (!_scrollRoot && _isSelected(_ch.root)) _scrollRoot = _ch.root;\n\
        }} else {{\n\
          const _wasSel = _isSelected(_entry.handle.root);\n\
          _entry.sync(views, _row);\n\
          if (!_wasSel && !_scrollRoot && _isSelected(_entry.handle.root)) _scrollRoot = _entry.handle.root;\n\
        }}\n\
        _roots.push(_entry.handle.root);\n",
                    js_str(comp_name),
                    js_str(comp_name),
                ));
            }
            ResolvedEachBody::Match { discriminant, .. } => {
                out.push_str(&format!(
                    "        const _disc = _discriminant(_row[{}]);\n\
        let _entry = _list_{ei}.get(_key);\n\
        if (_entry && _entry.variant !== _disc) {{\n\
          _entry.dispose();\n\
          _list_{ei}.delete(_key);\n\
          _entry = undefined;\n\
        }}\n\
        if (!_entry) {{\n\
          switch (_disc) {{\n",
                    js_str(discriminant)
                ));
                for (variant, comp_name, child_fn) in arm_fns {
                    out.push_str(&format!(
                        "            case {}: {{\n\
              const _ch = _createDomComp(rt, {});\n\
              const _bound = {child_fn}(_ch, rt, true);\n\
              try {{\n\
                _bound.sync(views, _row);\n\
              }} catch (_err) {{\n\
                _bound.dispose();\n\
                throw _err;\n\
              }}\n\
              _entry = {{ variant: _disc, handle: _ch, sync: _bound.sync, dispose: _bound.dispose }};\n\
              _list_{ei}.set(_key, _entry);\n\
              _newRoots.push(_ch.root);\n\
              if (!_scrollRoot && _isSelected(_ch.root)) _scrollRoot = _ch.root;\n\
              break;\n\
            }}\n",
                        js_str(variant),
                        js_str(comp_name),
                    ));
                }
                out.push_str(&format!(
                    "            default:\n\
              throw new Error(`pcm: unknown match variant \"${{_disc}}\" for slot {}`);\n\
          }}\n\
        }} else {{\n\
          const _wasSel = _isSelected(_entry.handle.root);\n\
          _entry.sync(views, _row);\n\
          if (!_wasSel && !_scrollRoot && _isSelected(_entry.handle.root)) _scrollRoot = _entry.handle.root;\n\
        }}\n\
        _roots.push(_entry.handle.root);\n",
                    each.slot
                ));
            }
        }
        out.push_str(&format!(
            "      }}\n\
      for (const [_oldKey, _oldEntry] of Array.from(_list_{ei}.entries())) {{\n\
        if (!_seen.has(_oldKey)) {{\n\
          _oldEntry.dispose();\n\
          _list_{ei}.delete(_oldKey);\n\
        }}\n\
      }}\n\
      _list_{ei}_mounted = _commitSlotList(handle, {}, _roots, patch, _list_{ei}_mounted);\n\
      for (let _ni = 0; _ni < _newRoots.length; _ni += 1) {{\n\
        if (_focusAutofocus(_newRoots[_ni])) break;\n\
      }}\n\
      if (_scrollRoot) _scrollNearest(_scrollRoot);\n\
    }}\n",
            js_str(&each.slot)
        ));
    }

    // Reconcile `extern` adapter slots
    for (xi, ex) in extern_slots.iter().enumerate() {
        let data_expr = match &ex.from {
            Some(f) => apply_transforms_linear(view_path_expr(f, scope_var), &ex.transforms),
            None => "undefined".into(),
        };
        out.push_str(&format!(
            "    {{\n\
      const _extData = {data_expr};\n\
      let _mountedNow = false;\n\
      if (!_ext_{xi}) {{\n\
        _ext_{xi} = _createDomExtern(rt, {}, _extData);\n\
        _ext_{xi}_prev = _extData;\n\
        _mountedNow = true;\n\
      }} else if (!Object.is(_extData, _ext_{xi}_prev)) {{\n\
        _ext_{xi}_prev = _extData;\n\
        _ext_{xi}.update(_extData);\n\
      }}\n\
      _commitSlot(handle, {}, _ext_{xi}.root, patch, _mountedNow);\n\
    }}\n",
            js_str(&ex.adapter),
            js_str(&ex.slot)
        ));
    }

    out.push_str("    handle.update(patch);\n");
    for (si, sb) in scroll_binds.iter().enumerate() {
        let mut sync_parts = Vec::new();
        if let Some(ref p) = sb.scope {
            sync_parts.push(format!("scope: {}", view_path_expr(p, scope_var)));
        }
        if let Some(ref p) = sb.snap {
            sync_parts.push(format!("snap: {}", view_path_expr(p, scope_var)));
        }
        if let Some(ref p) = sb.smooth {
            sync_parts.push(format!("smooth: {}", view_path_expr(p, scope_var)));
        }
        if let Some(ref p) = sb.anchor {
            sync_parts.push(format!("anchor: Boolean({})", view_path_expr(p, scope_var)));
        }
        if let Some(ref p) = sb.reset {
            sync_parts.push(format!("reset: {}", view_path_expr(p, scope_var)));
        }
        if let Some(each) = each_blocks.iter().find(|e| e.slot == sb.slot) {
            let col_expr = view_path_expr(&each.from, scope_var);
            sync_parts.push("changed: _schanged".to_string());
            out.push_str(&format!(
                "    {{\n\
      const _scol = {col_expr};\n\
      const _schanged = _scol !== _scroll_{si}_col;\n\
      _scroll_{si}_col = _scol;\n\
      _ensure_scroll_{si}().sync({{ {} }});\n\
    }}\n",
                sync_parts.join(", "),
            ));
        } else {
            out.push_str(&format!(
                "    _ensure_scroll_{si}().sync({{ {} }});\n",
                sync_parts.join(", "),
            ));
        }
    }
    out.push_str(
        "  };\n\
  return { sync, teardown, dispose };\n\
}\n\n",
    );
}

fn emit_dom_mount_fn(out: &mut String, m: &ResolvedMount, next_id: &mut usize) {
    *next_id += 1;
    let root_binder = format!("_bind_{}_{}", m.component, *next_id);
    let mut views_used = BTreeSet::new();
    collect_mount_views(m, &mut views_used);
    let views_js: Vec<String> = views_used.iter().map(|v| js_str(v)).collect();
    emit_dom_binder_fn(
        out,
        &root_binder,
        &m.props,
        &m.signals,
        &m.sub_mounts,
        &m.when_mounts,
        &m.match_mounts,
        &m.each_blocks,
        &m.extern_slots,
        &m.scroll_binds,
        false,
        next_id,
    );
    out.push_str(&format!(
        "export function mount{}Dom(handle: PcmDomHandle, rt: PcmDomRuntime): () => void {{\n\
  let root: ReturnType<typeof {root_binder}> | null = null;\n\
  const unsubs: Array<() => void> = [];\n\
  const flushTask: PcmDomFlushTask = {{\n\
    depth: 0,\n\
    alive: true,\n\
    flush() {{\n\
      if (root && flushTask.alive) root.sync(rt.getViews());\n\
    }},\n\
  }};\n\
  const scheduleSync = (): void => {{\n\
    if (!flushTask.alive) return;\n\
    if (rt.scheduler) {{\n\
      rt.scheduler.schedule(flushTask);\n\
    }} else {{\n\
      flushTask.flush();\n\
    }}\n\
  }};\n\
  try {{\n\
    root = {root_binder}(handle, rt, true);\n\
    root.sync(rt.getViews());\n\
    const _viewNames: readonly string[] = [{}];\n\
    if (typeof rt.subscribeView === \"function\" && _viewNames.length > 0) {{\n\
      for (let i = 0; i < _viewNames.length; i += 1) {{\n\
        unsubs.push(rt.subscribeView(_viewNames[i], scheduleSync));\n\
      }}\n\
    }} else {{\n\
      unsubs.push(rt.subscribe(scheduleSync));\n\
    }}\n\
  }} catch (_err) {{\n\
    flushTask.alive = false;\n\
    for (let i = unsubs.length - 1; i >= 0; i -= 1) {{\n\
      try {{ unsubs[i](); }} catch {{ /* ignore */ }}\n\
    }}\n\
    unsubs.length = 0;\n\
    if (root) {{\n\
      root.dispose();\n\
    }}\n\
    throw _err;\n\
  }}\n\
  const activeRoot = root;\n\
  return () => {{\n\
    flushTask.alive = false;\n\
    for (let i = unsubs.length - 1; i >= 0; i -= 1) {{\n\
      try {{ unsubs[i](); }} catch {{ /* ignore */ }}\n\
    }}\n\
    unsubs.length = 0;\n\
    activeRoot.dispose();\n\
  }};\n\
}}\n\n",
        m.component,
        views_js.join(", ")
    ));
}
