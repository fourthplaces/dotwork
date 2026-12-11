//! Pure Paperclip -> A2UI v1.0 `catalog.json` exporter (T54 / T66).
//!
//! Reads untargeted `public type ...Props` contracts and matching target implementations
//! (`implements api.*Props`) + docco comments across one or more [`PcGraph`]s and emits a
//! spec-accurate A2UI v1.0 Component Catalog JSON document:
//! - `protocolVersion: "1.0"` and curated LLM `instructions`
//! - Dynamic value schemas (`DynamicString`, `DynamicNumber`, `DynamicInteger`, `DynamicBoolean`,
//!   `Child`, `ChildList`) plus referenced named `public type` `$defs`
//! - Structural composition constraints (`allowedParents`, `allowedChildren`, including `[]` leaves)
//! - Explicit `functions` map with `allowedCallers` and `requiresUserActivation`
//! - Explicit component `allowlist` and `hidden_props` / `global_hidden_props` filtering so kits
//!   never expose internal components or host-injected theme props to LLMs
//! - UAX #31 identifier validation, relative `sourceFile` paths, and **zero catalog-level `theme`**
//!
//! Paperclip core stays 100% pure: zero A2UI syntax, wire state, or RPC concepts inside `.pc`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::ast::{
    ComponentDecl, DocComment, Expr, PrimitiveType, TypeDecl, TypeExpr, TypeLiteral, VariantKind,
};
use crate::expand::collect_declared_slots;
use crate::semantic::PcGraph;

/// Who is allowed to invoke a declared A2UI v1.0 catalog function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum A2uiFunctionCaller {
    Model,
    User,
    Host,
}

/// Spec-accurate A2UI v1.0 catalog function declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiFunctionSpec {
    pub description: String,
    #[serde(default = "default_empty_object_schema")]
    pub parameters: Value,
    #[serde(default)]
    pub allowed_callers: Vec<A2uiFunctionCaller>,
    #[serde(default)]
    pub requires_user_activation: bool,
}

fn default_empty_object_schema() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false
    })
}

/// Configuration & curation options for A2UI v1.0 catalog export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiCatalogOptions {
    pub catalog_id: String,
    pub title: String,
    pub description: String,
    /// Optional workspace root prefix stripped from `sourceFile` paths for deterministic output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_dir: Option<String>,
    /// Optional custom LLM system instructions used as top-level `instructions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// When non-empty, ONLY components listed here are exported (explicit curation allowlist).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowlist: Vec<String>,
    /// Prop names hidden globally across every exported component (e.g. host-injected tokens).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_hidden_props: Vec<String>,
    /// Per-component prop names hidden from the LLM schema (e.g. host-injected theme props).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden_props: BTreeMap<String, Vec<String>>,
    /// Per-component structural `allowedParents` constraint.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub allowed_parents: BTreeMap<String, Vec<String>>,
    /// Per-component structural `allowedChildren` constraint (`[]` explicitly declares a leaf).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub allowed_children: BTreeMap<String, Vec<String>>,
    /// Explicit A2UI v1.0 `functions` map (`name -> spec`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub functions: BTreeMap<String, A2uiFunctionSpec>,
}

impl Default for A2uiCatalogOptions {
    fn default() -> Self {
        Self {
            catalog_id: "paperclip/catalog".to_string(),
            title: "Paperclip UI Catalog".to_string(),
            description: "Multi-target component catalog generated from Paperclip (.pc) contracts."
                .to_string(),
            base_dir: None,
            instructions: None,
            allowlist: Vec::new(),
            global_hidden_props: Vec::new(),
            hidden_props: BTreeMap::new(),
            allowed_parents: BTreeMap::new(),
            allowed_children: BTreeMap::new(),
            functions: BTreeMap::new(),
        }
    }
}

fn is_forbidden_js_identifier(name: &str) -> bool {
    matches!(name, "__proto__" | "constructor" | "prototype")
}

/// Validates a catalog component or function name against UAX #31 identifier syntax
/// (`XID_Start` / `_` followed by zero or more `XID_Continue` characters), excluding
/// JavaScript prototype-chain hazards (`__proto__`, `constructor`, `prototype`).
pub fn is_uax31_identifier(name: &str) -> bool {
    if is_forbidden_js_identifier(name) {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let valid_start = first == '_' || first.is_alphabetic();
    if !valid_start {
        return false;
    }
    chars.all(|c| c == '_' || c.is_alphanumeric())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImplSummary {
    targets: BTreeSet<String>,
    variants: BTreeMap<String, Value>,
    slots: Vec<String>,
    doc: Option<String>,
}

fn dynamic_value_defs() -> Map<String, Value> {
    let path_ref = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "RFC 6901 JSON Pointer into the surface data model (e.g. \"/item/title\")." }
        },
        "required": ["path"],
        "additionalProperties": false
    });
    let call_ref = json!({
        "type": "object",
        "properties": {
            "call": { "type": "string", "description": "Declared catalog function name." },
            "args": { "type": "object" }
        },
        "required": ["call"],
        "additionalProperties": false
    });
    let mut defs = Map::new();
    defs.insert(
        "DynamicString".to_string(),
        json!({ "anyOf": [{ "type": "string" }, path_ref, call_ref] }),
    );
    defs.insert(
        "DynamicNumber".to_string(),
        json!({ "anyOf": [{ "type": "number" }, path_ref, call_ref] }),
    );
    defs.insert(
        "DynamicInteger".to_string(),
        json!({ "anyOf": [{ "type": "integer" }, path_ref, call_ref] }),
    );
    defs.insert(
        "DynamicBoolean".to_string(),
        json!({ "anyOf": [{ "type": "boolean" }, path_ref, call_ref] }),
    );
    defs.insert(
        "Child".to_string(),
        json!({
            "type": "string",
            "description": "Component ID referencing a single child in the surface adjacency list."
        }),
    );
    defs.insert(
        "ChildList".to_string(),
        json!({
            "anyOf": [
                {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Explicit ordered list of child component IDs."
                },
                {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "JSON Pointer to an array in the data model." },
                        "componentId": { "type": "string", "description": "Template component ID instantiated per array item." }
                    },
                    "required": ["path", "componentId"],
                    "additionalProperties": false
                }
            ]
        }),
    );
    defs
}

fn is_prop_hidden(opts: &A2uiCatalogOptions, comp_name: &str, prop_name: &str) -> bool {
    if opts.global_hidden_props.iter().any(|p| p == prop_name) {
        return true;
    }
    opts.hidden_props
        .get(comp_name)
        .is_some_and(|list| list.iter().any(|p| p == prop_name))
}

fn is_component_allowed(opts: &A2uiCatalogOptions, comp_name: &str) -> bool {
    if !is_uax31_identifier(comp_name) {
        return false;
    }
    opts.allowlist.is_empty() || opts.allowlist.iter().any(|c| c == comp_name)
}

fn slot_schema_for_name(slot_name: &str) -> Value {
    if matches!(slot_name, "children" | "items" | "cards" | "rows" | "tabs") {
        json!({ "$ref": "#/$defs/ChildList" })
    } else {
        json!({ "$ref": "#/$defs/Child" })
    }
}

fn normalize_source_file(file: &str, base_dir: Option<&str>) -> String {
    let norm = file.replace('\\', "/");
    if let Some(base) = base_dir {
        let base_norm = base.replace('\\', "/");
        let base_trimmed = base_norm.trim_end_matches('/');
        if let Some(rel) = norm.strip_prefix(&format!("{base_trimmed}/")) {
            return rel.to_string();
        }
    }
    norm
}

fn collect_all_type_decls<'a>(
    types: &'a [TypeDecl],
    namespaces: &'a [crate::ast::NamespaceDecl],
    prefix: &str,
    out: &mut BTreeMap<String, &'a TypeDecl>,
) {
    for td in types {
        let qualified = if prefix.is_empty() {
            td.name.clone()
        } else {
            format!("{prefix}.{}", td.name)
        };
        out.entry(qualified).or_insert(td);
        out.entry(td.name.clone()).or_insert(td);
    }
    for ns in namespaces {
        let next_prefix = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        collect_all_type_decls(&ns.types, &ns.namespaces, &next_prefix, out);
    }
}

/// Export a spec-accurate A2UI v1.0 `catalog.json` [`Value`] from one or more loaded [`PcGraph`]s.
pub fn export_a2ui_catalog(graphs: &[&PcGraph], opts: &A2uiCatalogOptions) -> Value {
    // 1. Deduplicate all documents across all provided graphs
    let mut docs_by_file: BTreeMap<String, &crate::ast::Document> = BTreeMap::new();
    for g in graphs {
        for (file, doc) in &g.documents {
            docs_by_file.entry(file.clone()).or_insert(doc);
        }
    }

    // 2. Collect ALL type declarations across documents & namespaces (including private helpers
    //    and referenced `*Props` contracts) so emitted `$ref`s never dangle in `$defs`.
    let mut named_type_decls: BTreeMap<String, &TypeDecl> = BTreeMap::new();
    for doc in docs_by_file.values() {
        collect_all_type_decls(&doc.types, &doc.namespaces, "", &mut named_type_decls);
    }

    // 3. Index every `public component` that `implements` a shared `public type ...Props`
    let mut impls_by_contract: BTreeMap<String, ImplSummary> = BTreeMap::new();
    let mut impls_by_name: BTreeMap<String, ImplSummary> = BTreeMap::new();

    for doc in docs_by_file.values() {
        let target = doc.effective_target().to_string();
        for comp in &doc.components {
            if !comp.is_public {
                continue;
            }
            let summary = summarize_component(comp, &target);
            if let Some(ref c_ref) = comp.implements {
                let contract_name = c_ref.segments.last().cloned().unwrap_or_default();
                if !contract_name.is_empty() {
                    merge_summary(
                        impls_by_contract
                            .entry(contract_name)
                            .or_insert_with(|| summary.clone()),
                        &summary,
                    );
                }
            }
            merge_summary(
                impls_by_name
                    .entry(comp.name.clone())
                    .or_insert_with(|| summary.clone()),
                &summary,
            );
        }
    }

    let mut defs = dynamic_value_defs();
    let mut referenced_defs: BTreeSet<String> = BTreeSet::new();

    // 4. Emit A2UI v1.0 components from untargeted `public type <Name>Props = { ... }` contracts
    let mut components = Map::new();
    let mut covered_comp_names: BTreeSet<String> = BTreeSet::new();

    for (file, doc) in &docs_by_file {
        let clean_source_file = normalize_source_file(file, opts.base_dir.as_deref());
        for td in &doc.types {
            if !td.is_public {
                continue;
            }
            let Some(comp_name) = component_name_from_contract(td) else {
                continue;
            };
            let TypeExpr::Record { ref fields } = td.ty else {
                continue;
            };
            covered_comp_names.insert(comp_name.clone());
            if !is_component_allowed(opts, &comp_name) {
                continue;
            }

            let mut props_map = Map::new();
            let mut required: Vec<String> = Vec::new();
            let mut inferred_variants = Map::new();
            let mut slots: Vec<String> = Vec::new();

            for field in fields {
                if is_prop_hidden(opts, &comp_name, &field.name) {
                    continue;
                }
                let inner_ty = unwrap_optional(&field.ty);
                if matches!(
                    inner_ty,
                    TypeExpr::Primitive {
                        primitive: PrimitiveType::Slot
                    }
                ) && !slots.contains(&field.name)
                {
                    slots.push(field.name.clone());
                }
                let mut schema =
                    type_expr_to_a2ui_schema(&field.ty, &field.name, &mut referenced_defs);
                if let Some(doc_str) = doc_summary(&field.doc) {
                    attach_description(&mut schema, doc_str);
                }
                props_map.insert(field.name.clone(), schema);
                let is_opt = field.optional || matches!(field.ty, TypeExpr::Optional { .. });
                if !is_opt {
                    required.push(field.name.clone());
                }
                if is_opt {
                    if matches!(
                        inner_ty,
                        TypeExpr::Primitive {
                            primitive: PrimitiveType::Bool
                        }
                    ) {
                        inferred_variants.insert(field.name.clone(), json!({ "kind": "boolean" }));
                    } else if let Some(opts_enum) = string_literal_union(inner_ty) {
                        inferred_variants.insert(
                            field.name.clone(),
                            json!({ "kind": "enum", "values": opts_enum }),
                        );
                    }
                }
            }

            let matched_impl = impls_by_contract
                .get(&td.name)
                .or_else(|| impls_by_name.get(&comp_name));

            let mut targets: Vec<String> = matched_impl
                .map(|m| m.targets.iter().cloned().collect())
                .unwrap_or_default();
            targets.sort();

            let mut variants = inferred_variants;
            if let Some(m) = matched_impl {
                for (k, v) in &m.variants {
                    // Only surface implementation variants that belong to the contract props
                    // (keeps `variants` 100% consistent with `props.additionalProperties: false`).
                    if !is_prop_hidden(opts, &comp_name, k) && props_map.contains_key(k) {
                        variants.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }

            if let Some(m) = matched_impl {
                for slot_name in &m.slots {
                    if is_prop_hidden(opts, &comp_name, slot_name) {
                        continue;
                    }
                    if !slots.contains(slot_name) {
                        slots.push(slot_name.clone());
                    }
                    if !props_map.contains_key(slot_name) {
                        props_map.insert(slot_name.clone(), slot_schema_for_name(slot_name));
                    }
                }
            }

            let description = doc_summary(&td.doc)
                .or_else(|| matched_impl.and_then(|m| m.doc.clone()))
                .unwrap_or_else(|| format!("{comp_name} component."));

            let prop_names: Vec<String> = props_map.keys().cloned().collect();
            let prompt_guidance = format!(
                "Use `{comp_name}` for {description} Required props: [{}]. Optional props: [{}].",
                required.join(", "),
                prop_names
                    .iter()
                    .filter(|p| !required.contains(p))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            );

            let mut comp_obj = Map::new();
            comp_obj.insert("description".to_string(), Value::String(description));
            comp_obj.insert("contract".to_string(), Value::String(td.name.clone()));
            comp_obj.insert("sourceFile".to_string(), Value::String(clean_source_file.clone()));
            comp_obj.insert("targets".to_string(), json!(targets));
            comp_obj.insert(
                "props".to_string(),
                json!({
                    "type": "object",
                    "properties": props_map,
                    "required": required,
                    "additionalProperties": false,
                }),
            );
            comp_obj.insert("variants".to_string(), Value::Object(variants));
            comp_obj.insert("slots".to_string(), json!(slots));
            if let Some(parents) = opts.allowed_parents.get(&comp_name) {
                comp_obj.insert("allowedParents".to_string(), json!(parents));
            }
            if let Some(children) = opts.allowed_children.get(&comp_name) {
                comp_obj.insert("allowedChildren".to_string(), json!(children));
            }
            comp_obj.insert("promptGuidance".to_string(), Value::String(prompt_guidance));

            components.insert(comp_name, Value::Object(comp_obj));
        }
    }

    // 5. Also include standalone `public component`s that don't have a separate `*Props` contract
    for (file, doc) in &docs_by_file {
        let clean_source_file = normalize_source_file(file, opts.base_dir.as_deref());
        for comp in &doc.components {
            if !comp.is_public || covered_comp_names.contains(&comp.name) {
                continue;
            }
            covered_comp_names.insert(comp.name.clone());
            if !is_component_allowed(opts, &comp.name) {
                continue;
            }
            let mut props_map = Map::new();
            let mut required: Vec<String> = Vec::new();
            let mut slots: Vec<String> = Vec::new();
            for (_, p) in comp.all_props() {
                if is_prop_hidden(opts, &comp.name, &p.name) {
                    continue;
                }
                if p.type_expr.as_ref().is_some_and(|te| {
                    matches!(
                        unwrap_optional(te),
                        TypeExpr::Primitive {
                            primitive: PrimitiveType::Slot
                        }
                    )
                }) && !slots.contains(&p.name)
                {
                    slots.push(p.name.clone());
                }
                let mut schema = p
                    .type_expr
                    .as_ref()
                    .map(|te| type_expr_to_a2ui_schema(te, &p.name, &mut referenced_defs))
                    .unwrap_or_else(|| infer_schema_from_default(p.default.as_ref()));
                if let Some(doc_str) = doc_summary(&p.doc) {
                    attach_description(&mut schema, doc_str);
                }
                props_map.insert(p.name.clone(), schema);
                let is_opt = p.optional
                    || p.default.is_some()
                    || matches!(p.type_expr, Some(TypeExpr::Optional { .. }));
                if !is_opt {
                    required.push(p.name.clone());
                }
            }
            let summary = impls_by_name.get(&comp.name);
            if let Some(s) = summary {
                for slot_name in &s.slots {
                    if is_prop_hidden(opts, &comp.name, slot_name) {
                        continue;
                    }
                    if !slots.contains(slot_name) {
                        slots.push(slot_name.clone());
                    }
                    if !props_map.contains_key(slot_name) {
                        props_map.insert(slot_name.clone(), slot_schema_for_name(slot_name));
                    }
                }
            }
            let variants: Map<String, Value> = summary
                .map(|s| {
                    s.variants
                        .iter()
                        .filter(|(k, _)| !is_prop_hidden(opts, &comp.name, k))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            // Ensure declared standalone variants are also valid optional properties in `props.properties`.
            for (v_name, v_meta) in &variants {
                if !props_map.contains_key(v_name) {
                    if v_meta.get("kind").and_then(Value::as_str) == Some("enum") {
                        let vals = v_meta
                            .get("values")
                            .cloned()
                            .unwrap_or_else(|| Value::Array(Vec::new()));
                        props_map.insert(
                            v_name.clone(),
                            json!({
                                "anyOf": [
                                    { "type": "string", "enum": vals },
                                    { "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"], "additionalProperties": false },
                                    { "type": "object", "properties": { "call": { "type": "string" }, "args": { "type": "object" } }, "required": ["call"], "additionalProperties": false }
                                ]
                            }),
                        );
                    } else {
                        props_map.insert(
                            v_name.clone(),
                            json!({ "$ref": "#/$defs/DynamicBoolean" }),
                        );
                    }
                }
            }

            let description =
                doc_summary(&comp.doc).unwrap_or_else(|| format!("{} component.", comp.name));

            let mut comp_obj = Map::new();
            comp_obj.insert("description".to_string(), Value::String(description.clone()));
            comp_obj.insert("sourceFile".to_string(), Value::String(clean_source_file.clone()));
            comp_obj.insert(
                "targets".to_string(),
                json!(summary
                    .map(|s| s.targets.iter().cloned().collect::<Vec<_>>())
                    .unwrap_or_default()),
            );
            comp_obj.insert(
                "props".to_string(),
                json!({
                    "type": "object",
                    "properties": props_map,
                    "required": required,
                    "additionalProperties": false,
                }),
            );
            comp_obj.insert("variants".to_string(), Value::Object(variants));
            comp_obj.insert("slots".to_string(), json!(slots));
            if let Some(parents) = opts.allowed_parents.get(&comp.name) {
                comp_obj.insert("allowedParents".to_string(), json!(parents));
            }
            if let Some(children) = opts.allowed_children.get(&comp.name) {
                comp_obj.insert("allowedChildren".to_string(), json!(children));
            }
            comp_obj.insert(
                "promptGuidance".to_string(),
                Value::String(format!("Use `{}`: {}", comp.name, description)),
            );

            components.insert(comp.name.clone(), Value::Object(comp_obj));
        }
    }

    // 6. Populate transitive `$defs` for any referenced named type declarations
    let mut visited_defs: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = referenced_defs.into_iter().collect();
    while let Some(def_name) = queue.pop() {
        if !visited_defs.insert(def_name.clone()) || defs.contains_key(&def_name) {
            continue;
        }
        let lookup = def_name.rsplit('.').next().unwrap_or(&def_name);
        if let Some(td) = named_type_decls
            .get(&def_name)
            .or_else(|| named_type_decls.get(lookup))
        {
            let mut nested = BTreeSet::new();
            let mut schema = type_expr_to_def_schema(&td.ty, lookup, &mut nested);
            if let Some(doc_str) = doc_summary(&td.doc) {
                attach_description(&mut schema, doc_str);
            }
            defs.insert(def_name, schema);
            for n in nested {
                if !visited_defs.contains(&n) {
                    queue.push(n);
                }
            }
        }
    }

    // 7. Filter `functions` strictly to valid UAX #31 identifiers.
    let mut functions_map = Map::new();
    for (fn_name, spec) in &opts.functions {
        if is_uax31_identifier(fn_name) {
            if let Ok(val) = serde_json::to_value(spec) {
                functions_map.insert(fn_name.clone(), val);
            }
        }
    }

    let instructions = opts.instructions.clone().unwrap_or_else(|| {
        format!(
            "A2UI v1.0 catalog `{}` ({} curated components). Emit flat adjacency-list payloads (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`) using only declared component names and schema-valid dynamic props (literals, `{{\"path\":\"/...\"}}`, or `{{\"call\":\"...\"}}`). Do not invent theme or color props; the host application injects its active theme environment.",
            opts.catalog_id,
            components.len(),
        )
    });

    // Note: NO top-level `theme` or `themeModes` key per A2UI v1.0 (host apps inject active themes).
    json!({
        "$schema": "https://a2ui.org/schemas/v1.0/catalog.schema.json",
        "protocolVersion": "1.0",
        "catalogId": opts.catalog_id,
        "title": opts.title,
        "description": opts.description,
        "instructions": instructions,
        "$defs": defs,
        "components": components,
        "functions": functions_map,
    })
}

/// Serialize an A2UI v1.0 `catalog.json` pretty-printed string.
pub fn export_a2ui_catalog_json(
    graphs: &[&PcGraph],
    opts: &A2uiCatalogOptions,
) -> Result<String, String> {
    let val = export_a2ui_catalog(graphs, opts);
    serde_json::to_string_pretty(&val).map_err(|e| format!("serialize A2UI catalog: {e}"))
}

fn attach_description(schema: &mut Value, description: String) {
    if let Value::Object(ref mut obj) = schema {
        obj.insert("description".to_string(), Value::String(description));
    }
}

fn unwrap_optional(ty: &TypeExpr) -> &TypeExpr {
    match ty {
        TypeExpr::Optional { inner } => unwrap_optional(inner),
        other => other,
    }
}

fn infer_schema_from_default(default: Option<&Expr>) -> Value {
    match default {
        Some(Expr::Bool(_)) => json!({ "$ref": "#/$defs/DynamicBoolean" }),
        Some(Expr::Number(n)) if n.fract() == 0.0 => json!({ "$ref": "#/$defs/DynamicInteger" }),
        Some(Expr::Number(_)) => json!({ "$ref": "#/$defs/DynamicNumber" }),
        _ => json!({ "$ref": "#/$defs/DynamicString" }),
    }
}

fn component_name_from_contract(td: &TypeDecl) -> Option<String> {
    let base = td.name.strip_suffix("Props")?;
    if base.is_empty() {
        return None;
    }
    Some(base.to_string())
}

fn doc_summary(doc: &Option<DocComment>) -> Option<String> {
    let raw = doc.as_ref()?.text.trim();
    if raw.is_empty() {
        None
    } else {
        Some(
            raw.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
        )
    }
}

fn summarize_component(comp: &ComponentDecl, target: &str) -> ImplSummary {
    let mut targets = BTreeSet::new();
    if target != "any" {
        targets.insert(target.to_string());
    }
    let mut variants = BTreeMap::new();
    for v in &comp.variants {
        match &v.kind {
            // Only prop-settable variants (zero runtime CSS/media/container triggers) are exposed.
            VariantKind::Boolean { name, triggers } if triggers.is_empty() => {
                variants.insert(name.clone(), json!({ "kind": "boolean" }));
            }
            VariantKind::Exclusive {
                group,
                states,
                triggers,
                ..
            } if triggers.is_empty() => {
                variants.insert(group.clone(), json!({ "kind": "enum", "values": states }));
            }
            _ => {}
        }
    }
    let slots = collect_declared_slots(comp)
        .into_iter()
        .map(|s| s.name.to_string())
        .collect();
    ImplSummary {
        targets,
        variants,
        slots,
        doc: doc_summary(&comp.doc),
    }
}

fn merge_summary(dst: &mut ImplSummary, src: &ImplSummary) {
    dst.targets.extend(src.targets.iter().cloned());
    for (k, v) in &src.variants {
        dst.variants.entry(k.clone()).or_insert_with(|| v.clone());
    }
    for s in &src.slots {
        if !dst.slots.contains(s) {
            dst.slots.push(s.clone());
        }
    }
    if dst.doc.is_none() {
        dst.doc = src.doc.clone();
    }
}

fn string_literal_union(ty: &TypeExpr) -> Option<Vec<String>> {
    match ty {
        TypeExpr::Optional { inner } => string_literal_union(inner),
        TypeExpr::Union { variants } => {
            let mut vals = Vec::new();
            for v in variants {
                match v {
                    TypeExpr::Literal {
                        value: TypeLiteral::Str(s),
                    } => vals.push(s.clone()),
                    _ => return None,
                }
            }
            (!vals.is_empty()).then_some(vals)
        }
        _ => None,
    }
}

fn wrap_dynamic_binding(schema: Value) -> Value {
    json!({
        "anyOf": [
            schema,
            {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": { "call": { "type": "string" }, "args": { "type": "object" } },
                "required": ["call"],
                "additionalProperties": false
            }
        ]
    })
}

fn type_expr_to_def_schema(
    ty: &TypeExpr,
    field_name: &str,
    referenced_defs: &mut BTreeSet<String>,
) -> Value {
    match ty {
        TypeExpr::Optional { inner } => type_expr_to_def_schema(inner, field_name, referenced_defs),
        TypeExpr::Record { fields } => {
            let mut props = Map::new();
            let mut req = Vec::new();
            for f in fields {
                props.insert(
                    f.name.clone(),
                    type_expr_to_a2ui_schema(&f.ty, &f.name, referenced_defs),
                );
                if !f.optional && !matches!(f.ty, TypeExpr::Optional { .. }) {
                    req.push(f.name.clone());
                }
            }
            json!({
                "type": "object",
                "properties": props,
                "required": req,
            })
        }
        TypeExpr::Array { element } => json!({
            "type": "array",
            "items": type_expr_to_a2ui_schema(element, field_name, referenced_defs),
        }),
        _ => type_expr_to_a2ui_schema(ty, field_name, referenced_defs),
    }
}

fn type_expr_to_a2ui_schema(
    ty: &TypeExpr,
    field_name: &str,
    referenced_defs: &mut BTreeSet<String>,
) -> Value {
    match ty {
        TypeExpr::Optional { inner } => type_expr_to_a2ui_schema(inner, field_name, referenced_defs),
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Seed | PrimitiveType::Asset => {
                json!({ "$ref": "#/$defs/DynamicString" })
            }
            PrimitiveType::Int => json!({ "$ref": "#/$defs/DynamicInteger" }),
            PrimitiveType::Number
            | PrimitiveType::Length
            | PrimitiveType::Percent
            | PrimitiveType::Angle => json!({ "$ref": "#/$defs/DynamicNumber" }),
            PrimitiveType::Bool => json!({ "$ref": "#/$defs/DynamicBoolean" }),
            PrimitiveType::Color => json!({ "$ref": "#/$defs/DynamicString", "format": "color" }),
            PrimitiveType::Insets => wrap_dynamic_binding(json!({ "type": "object" })),
            PrimitiveType::Vec2 => wrap_dynamic_binding(
                json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }),
            ),
            PrimitiveType::Vec3 => wrap_dynamic_binding(
                json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }),
            ),
            PrimitiveType::Slot => slot_schema_for_name(field_name),
        },
        TypeExpr::Literal { value } => match value {
            TypeLiteral::Str(s) => json!({ "const": s }),
            TypeLiteral::Int(i) => json!({ "const": i }),
            TypeLiteral::Number(n) => json!({ "const": n }),
            TypeLiteral::Bool(b) => json!({ "const": b }),
        },
        TypeExpr::Named { path } => {
            let name = path.display();
            referenced_defs.insert(name.clone());
            wrap_dynamic_binding(json!({ "$ref": format!("#/$defs/{name}") }))
        }
        TypeExpr::Record { .. } => {
            wrap_dynamic_binding(type_expr_to_def_schema(ty, field_name, referenced_defs))
        }
        TypeExpr::Array { .. } => {
            wrap_dynamic_binding(type_expr_to_def_schema(ty, field_name, referenced_defs))
        }
        TypeExpr::Tuple { elements } => wrap_dynamic_binding(json!({
            "type": "array",
            "prefixItems": elements
                .iter()
                .map(|el| type_expr_to_a2ui_schema(el, field_name, referenced_defs))
                .collect::<Vec<_>>(),
        })),
        TypeExpr::Union { variants } => {
            if let Some(opts) = string_literal_union(ty) {
                wrap_dynamic_binding(json!({ "type": "string", "enum": opts }))
            } else {
                json!({
                    "anyOf": variants
                        .iter()
                        .map(|v| type_expr_to_a2ui_schema(v, field_name, referenced_defs))
                        .collect::<Vec<_>>()
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    #[test]
    fn validates_uax31_identifiers() {
        assert!(is_uax31_identifier("FeedStoryCard"));
        assert!(is_uax31_identifier("_helper2"));
        assert!(is_uax31_identifier("confirmAction"));
        assert!(!is_uax31_identifier(""));
        assert!(!is_uax31_identifier("123Bad"));
        assert!(!is_uax31_identifier("bad-name"));
        assert!(!is_uax31_identifier("bad name"));
    }

    #[test]
    fn exports_spec_accurate_a2ui_v1_catalog_with_curation_defs_and_trigger_filtering() {
        let props = r#"
public type StoryBadge = {
  label: string
  verified?: bool
}

/** Compact news feed story card with source attribution and claim count. */
public type FeedStoryCardProps = {
  title: string
  summary: string
  claimCount: int
  badge?: StoryBadge
  saved?: bool
}

/** Interactive category filter chip supporting small and medium density. */
public type FilterChipProps = {
  label: string
  count: int
  selected?: bool
  size?: "sm" | "md"
}

/** Live synthesis status banner with host-injected theme hex props. */
public type StatusBannerProps = {
  statusText: string
  accentHex: string
  groundHex: string
  active?: bool
}

/** Internal layout helper that should NOT leak when allowlist is active. */
public type InternalDebugRowProps = {
  rawJson: string
}
"#;
        let web = r##"
target html
import "./props.pc" as api
public component FeedStoryCard implements api.FeedStoryCardProps {
  prop title: string = ""
  prop summary: string = ""
  prop claimCount: int = 0
  variant saved
  variant narrow trigger { container.width < 360px }
  render article { text title }
}
public component FilterChip implements api.FilterChipProps {
  prop label: string = ""
  prop count: int = 0
  variant selected
  variant size = sm | md
  render button { text label }
}
public component StatusBanner implements api.StatusBannerProps {
  prop statusText: string = ""
  prop accentHex: string = "#000000"
  prop groundHex: string = "#ffffff"
  variant active
  render div { text statusText }
}
public component InternalDebugRow implements api.InternalDebugRowProps {
  prop rawJson: string = ""
  render pre { text rawJson }
}
"##;
        let ios = r#"
target swiftui
import "./props.pc" as api
public component FeedStoryCard implements api.FeedStoryCardProps {
  prop title: string = ""
  prop summary: string = ""
  prop claimCount: int = 0
  variant saved
  render VStack { Text { text title } }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("/workspace/kit/props.pc", props)
            .with_file("/workspace/kit/web.pc", web)
            .with_file("/workspace/kit/ios.pc", ios);
        let g_web = PcGraph::load("/workspace/kit/web.pc", &loader).unwrap();
        let g_ios = PcGraph::load("/workspace/kit/ios.pc", &loader).unwrap();

        let mut hidden_props = BTreeMap::new();
        hidden_props.insert(
            "StatusBanner".to_string(),
            vec!["accentHex".to_string(), "groundHex".to_string()],
        );
        let mut allowed_parents = BTreeMap::new();
        allowed_parents.insert("FilterChip".to_string(), vec!["Stack".to_string()]);
        let mut allowed_children = BTreeMap::new();
        // Explicitly declare FilterChip as a leaf (empty array must be emitted!).
        allowed_children.insert("FilterChip".to_string(), Vec::new());

        let mut functions = BTreeMap::new();
        functions.insert(
            "bookmarkStory".to_string(),
            A2uiFunctionSpec {
                description: "Toggle saved bookmark state for a story.".to_string(),
                parameters: json!({
                    "type": "object",
                    "properties": { "storyId": { "type": "string" } },
                    "required": ["storyId"],
                    "additionalProperties": false
                }),
                allowed_callers: vec![A2uiFunctionCaller::User],
                requires_user_activation: true,
            },
        );
        functions.insert(
            "bad-fn-name".to_string(),
            A2uiFunctionSpec {
                description: "Invalid".to_string(),
                parameters: json!({}),
                allowed_callers: vec![A2uiFunctionCaller::Model],
                requires_user_activation: false,
            },
        );

        let catalog = export_a2ui_catalog(
            &[&g_web, &g_ios],
            &A2uiCatalogOptions {
                catalog_id: "kit/editorial-v1".to_string(),
                title: "Editorial Kit".to_string(),
                description: "Curated multi-target catalog".to_string(),
                base_dir: Some("/workspace/kit".to_string()),
                allowlist: vec![
                    "FeedStoryCard".to_string(),
                    "FilterChip".to_string(),
                    "StatusBanner".to_string(),
                ],
                hidden_props,
                allowed_parents,
                allowed_children,
                functions,
                ..Default::default()
            },
        );

        assert_eq!(catalog["protocolVersion"], "1.0");
        assert!(catalog.get("theme").is_none());
        assert!(catalog.get("themeModes").is_none());
        // Referenced named type `StoryBadge` MUST be emitted into `$defs` (zero dangling `$ref`)!
        assert!(catalog["$defs"]["StoryBadge"].is_object());
        assert_eq!(
            catalog["$defs"]["StoryBadge"]["properties"]["label"]["$ref"],
            "#/$defs/DynamicString"
        );

        // Runtime trigger variant `narrow` must NOT leak into FeedStoryCard.variants!
        let card = &catalog["components"]["FeedStoryCard"];
        assert_eq!(card["sourceFile"], "props.pc");
        assert!(card["variants"].get("narrow").is_none());
        assert!(card["variants"].get("saved").is_some());

        // Leaf `allowedChildren: []` is preserved!
        let chip = &catalog["components"]["FilterChip"];
        assert_eq!(chip["allowedParents"], json!(["Stack"]));
        assert_eq!(chip["allowedChildren"], json!([]));

        // Host-injected props stripped
        let banner = &catalog["components"]["StatusBanner"];
        assert!(banner["props"]["properties"].get("accentHex").is_none());
        assert!(banner["props"]["properties"].get("groundHex").is_none());
        assert!(catalog["components"].get("InternalDebugRow").is_none());
        assert!(catalog["functions"].get("bad-fn-name").is_none());
    }
}
