//! Pure Paperclip -> A2UI v1.0 `catalog.json` exporter (T54).
//!
//! Reads untargeted `public type ...Props` contracts (`examples/prism-phone/pc/props.pc`)
//! and matching target implementations (`implements api.*Props`) + docco comments across
//! one or more [`PcGraph`]s and emits a valid A2UI v1.0 Component Catalog JSON document
//! (`components`, typed JSON Schema `props`, `variants`, `slots`, `targets`, and
//! `promptInstructions`) so a single `.pc` contract feeds **Web + iOS SwiftUI + A2UI agents**.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::ast::{ComponentDecl, DocComment, PrimitiveType, TypeDecl, TypeExpr, TypeLiteral, VariantKind};
use crate::expand::collect_declared_slots;
use crate::semantic::PcGraph;

/// Configuration options for A2UI v1.0 catalog export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct A2uiCatalogOptions {
    pub catalog_id: String,
    pub title: String,
    pub description: String,
}

impl Default for A2uiCatalogOptions {
    fn default() -> Self {
        Self {
            catalog_id: "paperclip/catalog".to_string(),
            title: "Paperclip UI Catalog".to_string(),
            description: "Multi-target component catalog generated from Paperclip (.pc) contracts."
                .to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImplSummary {
    targets: BTreeSet<String>,
    variants: BTreeMap<String, Value>,
    slots: Vec<String>,
    doc: Option<String>,
}

/// Export an A2UI v1.0 `catalog.json` [`Value`] from one or more loaded [`PcGraph`]s.
pub fn export_a2ui_catalog(graphs: &[&PcGraph], opts: &A2uiCatalogOptions) -> Value {
    // 1. Deduplicate all documents across all provided graphs
    let mut docs_by_file: BTreeMap<String, &crate::ast::Document> = BTreeMap::new();
    for g in graphs {
        for (file, doc) in &g.documents {
            docs_by_file.entry(file.clone()).or_insert(doc);
        }
    }

    // 2. Index every `public component` that `implements` a shared `public type ...Props`
    let mut impls_by_contract: BTreeMap<String, ImplSummary> = BTreeMap::new();
    let mut impls_by_name: BTreeMap<String, ImplSummary> = BTreeMap::new();
    let mut all_modes: BTreeSet<String> = BTreeSet::new();

    for doc in docs_by_file.values() {
        let target = doc.effective_target().to_string();
        for dv in &doc.variants {
            if dv.is_public && dv.triggers.is_empty() {
                all_modes.insert(dv.name.clone());
            }
        }
        for comp in &doc.components {
            if !comp.is_public {
                continue;
            }
            let summary = summarize_component(comp, &target);
            if let Some(ref c_ref) = comp.implements {
                let contract_name = c_ref.segments.last().cloned().unwrap_or_default();
                if !contract_name.is_empty() {
                    merge_summary(
                        impls_by_contract.entry(contract_name).or_insert_with(|| summary.clone()),
                        &summary,
                    );
                }
            }
            merge_summary(
                impls_by_name.entry(comp.name.clone()).or_insert_with(|| summary.clone()),
                &summary,
            );
        }
    }

    // 3. Emit A2UI components from every untargeted `public type <Name>Props = { ... }` contract
    let mut components = Map::new();
    let mut covered_comp_names: BTreeSet<String> = BTreeSet::new();

    for (file, doc) in &docs_by_file {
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

            let mut props_map = Map::new();
            let mut required: Vec<String> = Vec::new();
            let mut inferred_variants = Map::new();

            for field in fields {
                let mut schema = type_expr_to_json_schema(&field.ty);
                if let Some(doc_str) = doc_summary(&field.doc) {
                    if let Value::Object(ref mut obj) = schema {
                        obj.insert("description".to_string(), Value::String(doc_str));
                    }
                }
                props_map.insert(field.name.clone(), schema.clone());
                if !field.optional && !matches!(field.ty, TypeExpr::Optional { .. }) {
                    required.push(field.name.clone());
                }
                if field.optional {
                    if let TypeExpr::Primitive {
                        primitive: PrimitiveType::Bool,
                    } = field.ty
                    {
                        inferred_variants.insert(field.name.clone(), json!({ "kind": "boolean" }));
                    } else if let Some(opts) = string_literal_union(&field.ty) {
                        inferred_variants.insert(
                            field.name.clone(),
                            json!({ "kind": "enum", "values": opts }),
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
                    variants.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }

            let slots: Vec<String> = matched_impl.map(|m| m.slots.clone()).unwrap_or_default();
            let description = doc_summary(&td.doc)
                .or_else(|| matched_impl.and_then(|m| m.doc.clone()))
                .unwrap_or_else(|| format!("{comp_name} component."));

            let prop_names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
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

            components.insert(
                comp_name,
                json!({
                    "description": description,
                    "contract": td.name,
                    "sourceFile": file,
                    "targets": targets,
                    "props": {
                        "type": "object",
                        "properties": props_map,
                        "required": required,
                        "additionalProperties": false,
                    },
                    "variants": variants,
                    "slots": slots,
                    "promptGuidance": prompt_guidance,
                }),
            );
        }
    }

    // 4. Also include standalone `public component`s that don't have a separate `*Props` contract
    for (file, doc) in &docs_by_file {
        for comp in &doc.components {
            if !comp.is_public || covered_comp_names.contains(&comp.name) {
                continue;
            }
            covered_comp_names.insert(comp.name.clone());
            let mut props_map = Map::new();
            let mut required: Vec<String> = Vec::new();
            for p in &comp.props {
                let mut schema = p
                    .type_expr
                    .as_ref()
                    .map(type_expr_to_json_schema)
                    .unwrap_or_else(|| json!({ "type": "string" }));
                if let Some(doc_str) = doc_summary(&p.doc) {
                    if let Value::Object(ref mut obj) = schema {
                        obj.insert("description".to_string(), Value::String(doc_str));
                    }
                }
                props_map.insert(p.name.clone(), schema);
                if p.default.is_none() && !p.optional {
                    required.push(p.name.clone());
                }
            }
            let summary = impls_by_name.get(&comp.name);
            let description = doc_summary(&comp.doc)
                .unwrap_or_else(|| format!("{} component.", comp.name));
            components.insert(
                comp.name.clone(),
                json!({
                    "description": description,
                    "sourceFile": file,
                    "targets": summary.map(|s| s.targets.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
                    "props": {
                        "type": "object",
                        "properties": props_map,
                        "required": required,
                        "additionalProperties": false,
                    },
                    "variants": summary.map(|s| Value::Object(s.variants.clone().into_iter().collect())).unwrap_or_else(|| json!({})),
                    "slots": summary.map(|s| s.slots.clone()).unwrap_or_default(),
                    "promptGuidance": format!("Use `{}`: {}", comp.name, description),
                }),
            );
        }
    }

    let prompt_instructions = format!(
        "A2UI v1.0 catalog `{}` ({} components). Emit flat adjacency-list component payloads using only declared component names and schema-valid props; all components render natively across declared targets.",
        opts.catalog_id,
        components.len(),
    );

    json!({
        "$schema": "https://a2ui.org/schemas/v1.0/catalog.schema.json",
        "a2uiVersion": "1.0",
        "catalogId": opts.catalog_id,
        "title": opts.title,
        "description": opts.description,
        "promptInstructions": prompt_instructions,
        "themeModes": all_modes.into_iter().collect::<Vec<_>>(),
        "components": components,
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
        Some(raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "))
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
            VariantKind::Boolean { name, .. } => {
                variants.insert(name.clone(), json!({ "kind": "boolean" }));
            }
            VariantKind::Exclusive { group, states, .. } => {
                variants.insert(group.clone(), json!({ "kind": "enum", "values": states }));
            }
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

fn type_expr_to_json_schema(ty: &TypeExpr) -> Value {
    match ty {
        TypeExpr::Optional { inner } => type_expr_to_json_schema(inner),
        TypeExpr::Primitive { primitive } => match primitive {
            PrimitiveType::String | PrimitiveType::Seed | PrimitiveType::Asset => {
                json!({ "type": "string" })
            }
            PrimitiveType::Int => json!({ "type": "integer" }),
            PrimitiveType::Number
            | PrimitiveType::Length
            | PrimitiveType::Percent
            | PrimitiveType::Angle => json!({ "type": "number" }),
            PrimitiveType::Bool => json!({ "type": "boolean" }),
            PrimitiveType::Color => json!({ "type": "string", "format": "color" }),
            PrimitiveType::Insets => json!({ "type": "object" }),
            PrimitiveType::Vec2 => json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }),
            PrimitiveType::Vec3 => json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }),
            PrimitiveType::Slot => json!({ "type": "string", "x-a2ui-slot": true }),
        },
        TypeExpr::Literal { value } => match value {
            TypeLiteral::Str(s) => json!({ "const": s }),
            TypeLiteral::Int(i) => json!({ "const": i }),
            TypeLiteral::Number(n) => json!({ "const": n }),
            TypeLiteral::Bool(b) => json!({ "const": b }),
        },
        TypeExpr::Named { path } => json!({ "$ref": format!("#/$defs/{}", path.display()) }),
        TypeExpr::Record { fields } => {
            let mut props = Map::new();
            let mut req = Vec::new();
            for f in fields {
                props.insert(f.name.clone(), type_expr_to_json_schema(&f.ty));
                if !f.optional {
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
            "items": type_expr_to_json_schema(element),
        }),
        TypeExpr::Tuple { elements } => json!({
            "type": "array",
            "prefixItems": elements.iter().map(type_expr_to_json_schema).collect::<Vec<_>>(),
        }),
        TypeExpr::Union { variants } => {
            if let Some(opts) = string_literal_union(ty) {
                json!({ "type": "string", "enum": opts })
            } else {
                json!({ "anyOf": variants.iter().map(type_expr_to_json_schema).collect::<Vec<_>>() })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    #[test]
    fn exports_a2ui_v1_catalog_from_shared_props_contracts_and_multi_target_impls() {
        let props = r#"
/** Compact news feed story card with source attribution and claim count. */
public type FeedStoryCardProps = {
  title: string
  summary: string
  claimCount: int
  saved?: bool
}

/** Interactive category filter chip supporting small and medium density. */
public type FilterChipProps = {
  label: string
  count: int
  selected?: bool
  size?: "sm" | "md"
}
"#;
        let web = r#"
target html
import "./props.pc" as api
public component FeedStoryCard implements api.FeedStoryCardProps {
  prop title: string = ""
  prop summary: string = ""
  prop claimCount: int = 0
  variant saved
  render article { text title }
}
public component FilterChip implements api.FilterChipProps {
  prop label: string = ""
  prop count: int = 0
  variant selected
  variant size = sm | md
  render button { text label }
}
"#;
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
            .with_file("props.pc", props)
            .with_file("web.pc", web)
            .with_file("ios.pc", ios);
        let g_web = PcGraph::load("web.pc", &loader).unwrap();
        let g_ios = PcGraph::load("ios.pc", &loader).unwrap();

        let catalog = export_a2ui_catalog(
            &[&g_web, &g_ios],
            &A2uiCatalogOptions {
                catalog_id: "prism/phone".to_string(),
                title: "Prism Phone".to_string(),
                description: "Prism UI Phone catalog".to_string(),
            },
        );
        assert_eq!(catalog["a2uiVersion"], "1.0");
        assert_eq!(catalog["catalogId"], "prism/phone");

        let card = &catalog["components"]["FeedStoryCard"];
        assert_eq!(card["contract"], "FeedStoryCardProps");
        assert!(card["description"].as_str().unwrap().contains("news feed story card"));
        assert_eq!(card["targets"], json!(["html", "swiftui"]));
        assert_eq!(card["props"]["properties"]["claimCount"]["type"], "integer");
        assert_eq!(card["props"]["required"], json!(["title", "summary", "claimCount"]));

        let chip = &catalog["components"]["FilterChip"];
        assert_eq!(chip["props"]["properties"]["size"]["enum"], json!(["sm", "md"]));
        assert_eq!(chip["variants"]["size"]["values"], json!(["sm", "md"]));
    }
}
