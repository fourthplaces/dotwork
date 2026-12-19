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
    ResolvedPayloadField, ResolvedPayloadValue, ResolvedPropBind, ResolvedSignalBind,
    ResolvedWhenMount,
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
  for (let i = 0; i < segs.length; i += 1) {\n\
    if (cur === null || cur === undefined || typeof cur !== \"object\") return undefined;\n\
    cur = (cur as Readonly<Record<string, unknown>>)[segs[i]];\n\
  }\n\
  return cur;\n\
}\n\n\
function _applyTransforms(value: unknown, names: readonly string[], transforms: PcmTransformRegistry): unknown {\n\
  let cur: unknown = value;\n\
  for (let i = 0; i < names.length; i += 1) {\n\
    const name = names[i];\n\
    const fn = transforms[name];\n\
    if (typeof fn !== \"function\") {\n\
      throw new Error(`pcm: missing required transform \"${name}\"`);\n\
    }\n\
    cur = fn(cur);\n\
  }\n\
  return cur;\n\
}\n\n\
const _SAFE_DATA_IMG_RE = /^data:image\\/(png|jpe?g|webp|gif|avif);base64,[a-z0-9+/=\\s]+$/i;\n\
const _SAFE_SCHEME_RE = /^(https?:|mailto:|tel:|\\/(?![/\\\\])|#|\\.\\.?\\/)/i;\n\n\
function _safeUrl(raw: unknown): string {\n\
  if (typeof raw !== \"string\") return \"about:blank\";\n\
  const cleaned = raw.replace(/[\\u0000-\\u001F\\u007F]+/g, \"\").trim();\n\
  if (!cleaned || /^(?:\\/\\/|\\/\\\\|\\\\)/.test(cleaned)) return \"about:blank\";\n\
  if (_SAFE_SCHEME_RE.test(cleaned) || _SAFE_DATA_IMG_RE.test(cleaned)) {\n\
    return cleaned;\n\
  }\n\
  const colonIdx = cleaned.indexOf(\":\");\n\
  const slashIdx = cleaned.indexOf(\"/\");\n\
  if (colonIdx === -1 || (slashIdx !== -1 && slashIdx < colonIdx)) {\n\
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
    if sends.len() == 1 {
        format!("!{can_accept_fn}({})", js_str(&sends[0]))
    } else {
        let ors: Vec<String> = sends
            .iter()
            .map(|s| format!("{can_accept_fn}({})", js_str(s)))
            .collect();
        format!("!({})", ors.join(" || "))
    }
}

// ── React TSX Codegen ────────────────────────────────────────────────────────

pub fn emit_react_mounts(mounts: &[ResolvedMount]) -> String {
    let mut out = String::new();
    out.push_str("// Auto-generated by `paperclip-mount` (.pcm) — DO NOT EDIT BY HAND.\n");
    out.push_str("import * as React from \"react\";\n\n");
    emit_shared_helpers(&mut out);
    out.push_str(
        "export type PcmComponentRegistry = Readonly<Record<string, React.ComponentType<Readonly<Record<string, unknown>>>>>;\n\
export type PcmExternRegistry = Readonly<Record<string, React.ComponentType<{ readonly data?: unknown }>>>;\n\n\
export interface PcmMountProps {\n\
  readonly views: Readonly<Record<string, unknown>>;\n\
  readonly send: (fact: string, payload?: Readonly<Record<string, unknown>>) => void;\n\
  readonly canAccept: (fact: string) => boolean;\n\
  readonly components: PcmComponentRegistry;\n\
  readonly externs?: PcmExternRegistry;\n\
  readonly transforms?: PcmTransformRegistry;\n\
}\n\n\
function _renderComp(\n\
  registry: PcmComponentRegistry,\n\
  name: string,\n\
  props: Readonly<Record<string, unknown>>,\n\
  key?: string,\n\
): React.ReactElement {\n\
  const Comp = registry[name];\n\
  if (!Comp) {\n\
    throw new Error(`pcm: missing registered component \"${name}\"`);\n\
  }\n\
  return key !== undefined ? React.createElement(Comp, { ...props, key }) : React.createElement(Comp, props);\n\
}\n\n\
void _getPath;\n\
void _applyTransforms;\n\
void _safeUrl;\n\
void _asCollection;\n\
void _checkedKey;\n\
void _discriminant;\n\
void _renderComp;\n\n",
    );

    for m in mounts {
        emit_react_mount_fn(&mut out, m);
    }
    out
}

fn emit_react_mount_fn(out: &mut String, m: &ResolvedMount) {
    let fn_name = format!("{}Mount", m.component);
    out.push_str(&format!(
        "export function {fn_name}({{ views, send, canAccept, components, externs = {{}}, transforms = {{}} }}: PcmMountProps): React.ReactElement {{\n\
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
        "  ",
        0,
    );
    out.push_str(&format!(
        "  const props: Readonly<Record<string, unknown>> = {props_obj};\n\
  return _renderComp(components, {}, props);\n\
}}\n\n",
        js_str(&m.component)
    ));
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
    indent: &str,
    depth: usize,
) -> String {
    let mut gate_by_disabled_prop: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in signals {
        if s.auto_disable {
            let key = format!("{}Disabled", s.signal);
            let entry = gate_by_disabled_prop.entry(key).or_default();
            if !entry.iter().any(|x| x == &s.send) {
                entry.push(s.send.clone());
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
            let gate = gate_expr(sends, "canAccept");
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
            let gate = gate_expr(sends, "canAccept");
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
            "{inner}{}: (() => {{ const Ext = externs[{}]; if (!Ext) {{ throw new Error(`pcm: missing extern adapter {}`); }} return React.createElement(Ext, {{ data: {data_expr} }}); }})(),",
            ex.slot,
            js_str(&ex.adapter),
            ex.adapter,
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
                &inner,
                depth + 1,
            );
            format!(
                "(() => {{ const _col = _asCollection({col_expr}, {}); const {seen_var} = new Set<string>(); return _col.map(({item_var}) => _renderComp(components, {}, {child_props}, {key_expr})); }})()",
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
                    &inner,
                    depth + 1,
                );
                branches.push(format!(
                    "{inner}  case {}: return _renderComp(components, {}, {arm_props}, {key_expr});",
                    js_str(&arm.variant),
                    js_str(&arm.component),
                ));
            }
            format!(
                "(() => {{ const _col = _asCollection({col_expr}, {}); const {seen_var} = new Set<string>(); return _col.map(({item_var}) => {{\n\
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
    let is_multi = m.machines.len() > 1;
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
                    ..
                } => walk_items(
                    props,
                    signals,
                    sub_mounts,
                    when_mounts,
                    match_mounts,
                    nested_each,
                    extern_slots,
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
    }
    walk_items(
        &m.props,
        &m.signals,
        &m.sub_mounts,
        &m.when_mounts,
        &m.match_mounts,
        &m.each_blocks,
        &m.extern_slots,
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
void _clearSlot;\n\n",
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
export type PcmDomComponentFactory = () => PcmDomHandle;\n\
export type PcmDomExternFactory = (data: unknown) => PcmDomExternHandle;\n\n\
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
void _clearSlot;\n\n",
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
            } => {
                let comp = component.as_deref().unwrap_or(&each.slot).to_string();
                *next_id += 1;
                let child_fn = format!("_bind_{}_{}", comp, *next_id);
                emit_dom_binder_fn(
                    out, &child_fn, rprops, rsignals, rsubs, rwhens, rmatches, rnested, rexterns,
                    true, next_id,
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

    // Reconcile `each` keyed child lists (minimal DOM moves + autofocus + scrollIntoViewNearest!)
    for (ei, each) in each_blocks.iter().enumerate() {
        let col_expr = view_path_expr(&each.from, scope_var);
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

    out.push_str(
        "    handle.update(patch);\n\
  };\n\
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
