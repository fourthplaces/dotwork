//! `target dotwork/brushwork` lowerer: lowers `.pc` Brushwork scenes, 3D spheres/landscapes,
//! particle flows & drawn arrows, multi-form characters (`variant form = ...`), `Scene extends`
//! inheritance, backplates, and `Enter / Change / Exit` transitions into canonical
//! `dotwork_brushwork::book::BookDocument`.

use std::collections::{BTreeMap, BTreeSet};

use dotwork_brushwork::book::{
    BookBackplate, BookDocument, BookEntity, BookHold, BookScene,
};
use dotwork_runtime::schema::document::{ParamTarget, PublicInterface, PublicParam, PublicRole};
use dotwork_runtime::schema::keyed::KeyedList;
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::eval::{eval_expr_with_props, shaded_palette_hex};
use paperclip::semantic::PcGraph;

mod emit;
mod entity;
#[cfg(test)]
mod tests;
mod transitions;

pub use emit::{book_theme_to_pc, book_to_pc};
use entity::{
    lower_entity_component_with_props, normalize_hex_value, normalize_spin_value,
    resolve_painting_expr, strip_consumed_shorthand_keys, synthesize_shorthand_painting,
};
use transitions::{
    build_node_transition_config, hold_transition_json, lower_named_transition,
    resolve_transition_arg, timed_prop_json, transition_canonical_key,
};

/// Lowered Brushwork [`BookDocument`] accompanied by real `.pc` AST `ElementNode.id` provenance
/// maps so designers and LLMs can address any entity or scene instance directly in `pc/eval`
/// and `pc/mutate`.
#[derive(Debug, Clone)]
pub struct LoweredBook {
    pub book: BookDocument,
    /// AST `ElementNode.id` of the root `Book` element.
    pub book_source_id: String,
    /// AST `ElementNode.id` of each `Scene` element in scene order.
    pub scene_source_ids: Vec<String>,
    /// Authored `Scene <alias>` element name of each scene (aligned with `scene_source_ids`).
    pub scene_aliases: Vec<Option<String>>,
    /// Maps each emitted `book.entities` key -> its component's root `render` `ElementNode.id`.
    pub entity_source_ids: BTreeMap<String, String>,
    /// Maps `(scene_index, hold_id)` -> the call-site `ElementNode.id` inside `Scene`.
    pub hold_source_ids: BTreeMap<(usize, String), String>,
    /// AST `ElementNode.id` of each book-level `Backplate`, aligned with `book.backplates`.
    pub backplate_source_ids: Vec<String>,
    /// Parent `Backplate.id` of each `Backplate` (from `.pc` AST nesting), aligned with `book.backplates`.
    pub backplate_parent_ids: Vec<Option<String>>,
}

/// Lower a `target dotwork/brushwork` `.pc` graph into a canonical [`BookDocument`].
pub fn lower_book(graph: &PcGraph, book_component: Option<&str>) -> Result<BookDocument, String> {
    lower_book_with_paintings(graph, book_component, &Map::new())
}

/// Lower a `target dotwork/brushwork` `.pc` graph into a canonical [`BookDocument`],
/// binding `painting: asset("...", layer: "...")` or `painting: "src.<id>"` references
/// against pre-sampled / vision-decomposed `existing_paintings` so live `.pc` edits never
/// lose sampled dot clouds.
pub fn lower_book_with_paintings(
    graph: &PcGraph,
    book_component: Option<&str>,
    existing_paintings: &Map<String, Value>,
) -> Result<BookDocument, String> {
    Ok(lower_book_with_source_map(graph, book_component, existing_paintings)?.book)
}

/// Lower a `target dotwork/brushwork` `.pc` graph into a [`LoweredBook`] containing both
/// the canonical [`BookDocument`] and real `.pc` AST `source_id` provenance maps.
pub fn lower_book_with_source_map(
    graph: &PcGraph,
    book_component: Option<&str>,
    existing_paintings: &Map<String, Value>,
) -> Result<LoweredBook, String> {
    let doc = graph.entry_doc()?;
    let target = doc.effective_target();
    if target != "dotwork/brushwork" {
        return Err(format!(
            "expected `target dotwork/brushwork`, found `target {target}`"
        ));
    }

    // Locate the root `Book` component (either explicitly named or the component whose `render` tag is `Book`)
    let book_comp = match book_component {
        Some(name) => doc
            .components
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| format!("book component `{name}` not found"))?,
        None => doc
            .components
            .iter()
            .find(|c| {
                c.render
                    .as_ref()
                    .is_some_and(|r| r.tag == "Book")
            })
            .ok_or_else(|| "no component rendering `Book` found in brushwork `.pc`".to_string())?,
    };

    let render = book_comp
        .render
        .as_ref()
        .ok_or_else(|| "Book component has no `render` block".to_string())?;

    let mut book_name = Some(book_comp.name.clone());
    let mut book_title_explicit: Option<String> = None;
    let mut book_change: Option<String> = None;
    let mut book_look: Option<Value> = None;
    let mut book_transparent = false;
    let mut changes_map: Map<String, Value> = Map::new();

    // Collect local/namespaced `transition <name> { ... }` presets into `book.changes`
    for (_qname, tr) in graph.collect_local_transitions(&graph.entry) {
        let key = transition_canonical_key(tr);
        changes_map.insert(key, lower_named_transition(graph, &graph.entry, tr));
    }

    for (k, v) in &render.args {
        let resolved = graph.resolve_expr(&graph.entry, v);
        match k.as_str() {
            "name" => {
                book_name = resolved.as_str_like().map(str::to_string);
            }
            "title" => {
                if let Some(t) = resolved.as_str_like() {
                    book_name = Some(t.to_string());
                    book_title_explicit = Some(t.to_string());
                }
            }
            "change" => {
                if let Some((cname, cval)) = resolve_transition_arg(graph, &graph.entry, v) {
                    if let Some(obj) = cval {
                        changes_map.entry(cname.clone()).or_insert(obj);
                    }
                    book_change = Some(cname);
                }
            }
            "transparent" => {
                if let Expr::Bool(b) = resolved {
                    book_transparent = b;
                }
            }
            "look" => {
                let val = expr_to_json_value(&resolved);
                if !val.is_null() {
                    book_look = Some(val);
                }
            }
            _ => {}
        }
    }

    // Lower root `Book` base `style { ... }` declarations:
    // - Structural book-root fields (`paintings`, `cast`, `layeredManifest`) stay on `book.unknown`.
    // - Surface look knobs (`ground`, `bg`, `glow`, `grain`, `paper`, `relief`, `framed`, etc.)
    //   live ONLY inside `book.look` so JS `bookOf()` never sees unknown root keys.
    let mut book_style_overrides: Map<String, Value> = Map::new();
    let mut book_root_style_fields: Map<String, Value> = Map::new();
    let empty_book_props = BTreeMap::new();
    for sb in &render.styles {
        if sb.variant_combos.is_empty() {
            for (k, v) in eval_style_block_with_props(graph, &graph.entry, sb, &empty_book_props) {
                if matches!(k.as_str(), "paintings" | "cast" | "layeredManifest") {
                    let jv = expr_to_json_value(&v);
                    if !jv.is_null() {
                        book_root_style_fields.insert(k, jv);
                    }
                    continue;
                }
                let json_val = match (k.as_str(), expr_to_json_value(&v)) {
                    ("ground" | "bg", Value::String(hex)) => parse_hex_rgb_array(&hex)
                        .unwrap_or(Value::String(hex)),
                    ("framed" | "accumulate", Value::Bool(b)) => {
                        Value::from(if b { 1.0 } else { 0.0 })
                    }
                    (_, other) => other,
                };
                if !json_val.is_null() {
                    book_style_overrides.insert(k, json_val);
                }
            }
        }
    }
    if !book_style_overrides.is_empty() {
        let mut merged = match book_look.take() {
            Some(Value::Object(map)) => map,
            Some(Value::String(preset)) => {
                let mut m = Map::new();
                m.insert("preset".to_string(), Value::String(preset));
                m
            }
            _ => Map::new(),
        };
        for (k, v) in book_style_overrides {
            merged.insert(k, v);
        }
        book_look = Some(Value::Object(merged));
    }

    // Collect color tokens (local + imported, including namespaced tokens) into `book.palette`
    fn collect_color_tokens(
        graph: &PcGraph,
        file: &str,
        tokens: &[TokenDecl],
        namespaces: &[NamespaceDecl],
        public_only: bool,
        prefix: &str,
        out: &mut Map<String, Value>,
    ) {
        for tok in tokens {
            if public_only && !tok.is_public {
                continue;
            }
            let resolved = graph.resolve_expr(file, &tok.value);
            if let Expr::HexColor(hex) = resolved {
                let key = if prefix.is_empty() {
                    tok.name.clone()
                } else {
                    format!("{prefix}.{}", tok.name)
                };
                out.insert(key, Value::String(hex));
            }
        }
        for ns in namespaces {
            if public_only && !ns.is_public {
                continue;
            }
            let next_prefix = if prefix.is_empty() {
                ns.name.clone()
            } else {
                format!("{prefix}.{}", ns.name)
            };
            collect_color_tokens(
                graph,
                file,
                &ns.tokens,
                &ns.namespaces,
                public_only,
                &next_prefix,
                out,
            );
        }
    }
    let mut palette = Map::new();
    collect_color_tokens(graph, &graph.entry, &doc.tokens, &doc.namespaces, false, "", &mut palette);
    for imp in &doc.imports {
        if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(&graph.entry, &imp.namespace) {
            collect_color_tokens(
                graph,
                &imp_file,
                &imp_doc.tokens,
                &imp_doc.namespaces,
                true,
                "",
                &mut palette,
            );
        }
    }

    // Pre-scan explicit `@id(...)` annotations across all loaded documents so two distinct
    // components can never silently collide on the same explicit id.
    let mut reserved_explicit_ids: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (doc_file, loaded_doc) in &graph.documents {
        for comp in &loaded_doc.components {
            if let Some(explicit_id) = comp.doc.as_ref().and_then(|d| d.string_annotation("id")) {
                let owner = (doc_file.clone(), comp.name.clone());
                if let Some((prev_file, prev_comp)) = reserved_explicit_ids.get(&explicit_id) {
                    if prev_file != doc_file || prev_comp != &comp.name {
                        return Err(format!(
                            "duplicate @id(\"{explicit_id}\"): `{doc_file}::{}` conflicts with `{prev_file}::{prev_comp}`",
                            comp.name
                        ));
                    }
                } else {
                    reserved_explicit_ids.insert(explicit_id, owner);
                }
            }
        }
    }

    let mut entities: Vec<(String, BookEntity)> = Vec::new();
    let mut entity_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut component_entities: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut specialized_entities: BTreeMap<(String, String, String), String> = BTreeMap::new();
    let mut entity_source_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut hold_source_ids: BTreeMap<(usize, String), String> = BTreeMap::new();
    let mut scene_source_ids: Vec<String> = Vec::new();
    let mut scene_aliases: Vec<Option<String>> = Vec::new();
    let mut scenes: Vec<BookScene> = Vec::new();
    let mut scenes_by_alias: BTreeMap<String, BookScene> = BTreeMap::new();
    let mut backplates: Vec<BookBackplate> = Vec::new();
    let mut backplate_source_ids: Vec<String> = Vec::new();
    let mut backplate_parent_ids: Vec<Option<String>> = Vec::new();
    let mut seen_backplate_ids: BTreeSet<String> = BTreeSet::new();

    // Pass 1: lower `Backplate` and top-level `Book` `Entity` definitions before `Scene` children
    // so `Hold <name>(...)` works regardless of declaration order inside `Book`.
    for child in &render.children {
        let ChildNode::Element(el) = child else {
            continue;
        };
        match el.tag.as_str() {
            "Backplate" => {
                lower_backplate_tree(
                    graph,
                    &graph.entry,
                    el,
                    None,
                    1.0,
                    &mut seen_backplate_ids,
                    &mut backplates,
                    &mut backplate_source_ids,
                    &mut backplate_parent_ids,
                )?;
            }
            "Entity" => {
                let empty_props = BTreeMap::new();
                let ent_id = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "id")
                    .and_then(|(_, v)| {
                        eval_expr_with_props(graph, &graph.entry, v, &empty_props)
                            .as_str_like()
                            .map(str::to_string)
                    })
                    .or_else(|| el.name.clone())
                    .unwrap_or_else(|| format!("entity_{}", entities.len()));
                if !entity_index.contains_key(&ent_id) {
                    let ent = lower_inline_entity_node(graph, &graph.entry, el, false);
                    entity_source_ids.insert(ent_id.clone(), el.id.clone());
                    let idx = entities.len();
                    entities.push((ent_id.clone(), ent));
                    entity_index.insert(ent_id, idx);
                }
            }
            _ => {}
        }
    }

    // Pass 2: lower `Scene` children against the complete entity table.
    for child in &render.children {
        let ChildNode::Element(el) = child else {
            continue;
        };
        if el.tag.as_str() == "Scene" {
                let mut scene = if let Some(ref base_alias) = el.extends {
                    scenes_by_alias
                        .get(base_alias)
                        .cloned()
                        .ok_or_else(|| format!("`Scene extends {base_alias}` references unknown scene `{base_alias}`"))?
                } else {
                    BookScene::default()
                };

                // Scene name & optional extra args (e.g. `change`, `bg`, `ambient`, `wind`, `wide`)
                for (k, v) in &el.args {
                    if k == "change" {
                        if let Some((cname, cval)) = resolve_transition_arg(graph, &graph.entry, v) {
                            if let Some(obj) = cval {
                                changes_map.entry(cname.clone()).or_insert(obj);
                            }
                            scene.unknown.insert("change".to_string(), Value::String(cname));
                        } else {
                            let resolved = graph.resolve_expr(&graph.entry, v);
                            scene
                                .unknown
                                .insert("change".to_string(), expr_to_json_value(&resolved));
                        }
                        continue;
                    }
                    let resolved = graph.resolve_expr(&graph.entry, v);
                    if k == "name" {
                        scene.name = resolved.as_str_like().map(str::to_string);
                    } else if k == "duration" {
                        // Timing only: `4500ms` -> 4.5 seconds, plain numbers as written.
                        scene.unknown.insert(k.clone(), timed_prop_json(k, &resolved));
                    } else {
                        scene.unknown.insert(k.clone(), expr_to_json_value(&resolved));
                    }
                }

                // Scene base style declarations (e.g. `wind`, `paper`, `atmosphere`, `brush`)
                for style in &el.styles {
                    if style.variant_combos.is_empty() {
                        for (k, v) in graph.flatten_style_block(&graph.entry, style) {
                            let val = if k == "duration" {
                                timed_prop_json(&k, &v)
                            } else {
                                expr_to_json_value(&v)
                            };
                            scene.unknown.insert(k, val);
                        }
                    }
                }

                // Scene holds (merge into inherited holds if `Scene extends`)
                let mut holds_vec: Vec<(String, BookHold)> = scene
                    .holds
                    .take()
                    .map(|kl| kl.0)
                    .unwrap_or_default();

                let scene_idx = scenes.len();
                let scene_label = el
                    .name
                    .clone()
                    .or_else(|| scene.name.as_ref().map(|n| format!("\"{n}\"")))
                    .unwrap_or_else(|| format!("#{scene_idx}"));
                let mut ctx = LowerSceneCtx {
                    scene_idx,
                    entities: &mut entities,
                    entity_index: &mut entity_index,
                    component_entities: &mut component_entities,
                    reserved_explicit_ids: &reserved_explicit_ids,
                    specialized_entities: &mut specialized_entities,
                    entity_source_ids: &mut entity_source_ids,
                    hold_source_ids: &mut hold_source_ids,
                    scene_label,
                    seen_names: BTreeMap::new(),
                    seen_hold_ids: BTreeMap::new(),
                };
                for sc_child in &el.children {
                    if let ChildNode::Element(inst) = sc_child {
                        if inst.tag == "Remove" {
                            if let Some((_, id_expr)) = inst.args.iter().find(|(k, _)| k == "id") {
                                if let Some(rem_id) =
                                    graph.resolve_expr(&graph.entry, id_expr).as_str_like()
                                {
                                    remove_hold_recursive(&mut holds_vec, rem_id);
                                }
                            }
                            continue;
                        }
                        // Inherited (`Scene extends`) holds are not in `seen_hold_ids`, so exactly one
                        // override per inherited id merges; a second one in this scene errors.
                        let (ent_id, hold, removed_children) =
                            lower_scene_instance(graph, &graph.entry, inst, &holds_vec, &mut ctx)?;
                        if let Some((_, existing)) = holds_vec.iter_mut().find(|(id, _)| id == &ent_id)
                        {
                            merge_hold(existing, hold, &removed_children);
                        } else {
                            holds_vec.push((ent_id, hold));
                        }
                    }
                }

                if !holds_vec.is_empty() {
                    scene.holds = Some(KeyedList(holds_vec));
                }

                if let Some(ref alias) = el.name {
                    scenes_by_alias.insert(alias.clone(), scene.clone());
                }
                scene_source_ids.push(el.id.clone());
                scene_aliases.push(el.name.clone());
                scenes.push(scene);
        }
    }

    let mut unknown = Map::new();
    if let Some(t) = book_title_explicit {
        unknown.insert("title".to_string(), Value::String(t));
    }
    if book_transparent {
        unknown.insert("transparent".to_string(), Value::Bool(true));
    }
    for (k, v) in book_root_style_fields {
        unknown.insert(k, v);
    }
    if !changes_map.is_empty() {
        unknown.insert("changes".to_string(), Value::Object(changes_map));
    }
    if let Some(ch) = book_change {
        unknown.insert("change".to_string(), Value::String(ch));
    }
    if let Some(look) = book_look {
        unknown.insert("look".to_string(), look);
    }

    // Lower root `Book` component `prop`s (and their `role`, `range`, `step`, `label` constraints)
    // into `BookDocument.interface` + `roleDefaults` / `tokenBindings` so Brushwork exposes a real
    // PublicInterface for Studio Mount Inspector and `@dotwork/player` live theme roles!
    let mut pub_params: Vec<PublicParam> = Vec::new();
    let mut pub_roles: BTreeMap<String, PublicRole> = BTreeMap::new();
    let mut role_defaults: Map<String, Value> = Map::new();
    let mut token_bindings: Map<String, Value> = Map::new();

    for (ns, prop) in book_comp.all_props() {
        let hidden = prop
            .constraint("hidden")
            .and_then(|e| match e {
                Expr::Bool(b) => Some(*b),
                _ => None,
            })
            .unwrap_or(false);
        if hidden {
            continue;
        }
        let id = prop
            .constraint("bind")
            .and_then(Expr::as_str_like)
            .map(str::to_string)
            .unwrap_or_else(|| match ns {
                Some(ns_name) => format!("{ns_name}.{}", prop.name),
                None => prop.name.clone(),
            });
        let label = prop
            .constraint("label")
            .and_then(Expr::as_str_like)
            .map(str::to_string);
        let default_val = prop.default.as_ref().map(|d| {
            let resolved = graph.resolve_expr(&graph.entry, d);
            expr_to_json_value(&resolved)
        });

        let mut p_extra = Map::new();
        if let Some(ref dv) = default_val {
            p_extra.insert("default".to_string(), dv.clone());
        }
        if let Some(ref ty) = prop.prop_type {
            p_extra.insert("type".to_string(), Value::String(ty.clone()));
        } else if let Some(Value::String(s)) = default_val.as_ref() {
            if s.starts_with('#') {
                p_extra.insert("type".to_string(), Value::String("color".to_string()));
            }
        } else if matches!(default_val, Some(Value::Number(_))) {
            p_extra.insert("type".to_string(), Value::String("number".to_string()));
        }
        if let Some(Expr::Range { min: lo, max: hi }) = prop.constraint("range") {
            p_extra.insert("min".to_string(), serde_json::json!(lo));
            p_extra.insert("max".to_string(), serde_json::json!(hi));
        }
        if let Some(Expr::Number(step)) = prop.constraint("step") {
            p_extra.insert("step".to_string(), serde_json::json!(step));
        }
        if let Some(Expr::Range { min: slo, max: shi }) = prop.constraint("sweet") {
            p_extra.insert("sweet".to_string(), serde_json::json!([slo, shi]));
        }

        let target = ParamTarget {
            node: "book".to_string(),
            param: id.clone(),
            unknown: Map::new(),
        };
        pub_params.push(PublicParam {
            id: id.clone(),
            label,
            target: target.clone(),
            unknown: p_extra,
        });

        if let Some(role_name) = prop.constraint("role").and_then(Expr::as_str_like) {
            let entry = pub_roles
                .entry(role_name.to_string())
                .or_insert_with(|| PublicRole {
                    role: role_name.to_string(),
                    targets: Vec::new(),
                    unknown: Map::new(),
                });
            entry.targets.push(target);
            if let Some(Value::String(hex)) = default_val.as_ref() {
                role_defaults.insert(role_name.to_string(), Value::String(hex.clone()));
                palette
                    .entry(role_name.to_string())
                    .or_insert_with(|| Value::String(hex.clone()));
            }
            if let Some(def_expr) = prop.default.as_ref() {
                let maybe_tok = match def_expr {
                    Expr::Var(rp) | Expr::Reference(rp) => graph
                        .resolve_token_canonical(&graph.entry, rp)
                        .map(|(_, cid, _)| cid),
                    _ => None,
                };
                if let Some(cid) = maybe_tok {
                    token_bindings.insert(role_name.to_string(), Value::String(cid));
                }
            }
        }
    }

    if !role_defaults.is_empty() {
        unknown.insert("roleDefaults".to_string(), Value::Object(role_defaults));
    }
    if !token_bindings.is_empty() {
        unknown.insert("tokenBindings".to_string(), Value::Object(token_bindings));
    }

    let interface = if pub_params.is_empty() && pub_roles.is_empty() {
        None
    } else {
        Some(PublicInterface {
            params: pub_params,
            roles: pub_roles.into_values().collect(),
            ..PublicInterface::default()
        })
    };

    let mut book = BookDocument {
        name: book_name,
        palette: if palette.is_empty() {
            None
        } else {
            Some(palette)
        },
        interface,
        entities: KeyedList(entities),
        scenes,
        backplates: if backplates.is_empty() {
            None
        } else {
            Some(backplates)
        },
        unknown,
    };
    // Authored inline `paintings` keys win and sampled paintings only fill missing keys.
    crate::hydrate_book_paintings(&mut book, existing_paintings);

    Ok(LoweredBook {
        book,
        book_source_id: render.id.clone(),
        scene_source_ids,
        scene_aliases,
        entity_source_ids,
        hold_source_ids,
        backplate_source_ids,
        backplate_parent_ids,
    })
}

struct LowerSceneCtx<'a> {
    scene_idx: usize,
    entities: &'a mut Vec<(String, BookEntity)>,
    entity_index: &'a mut BTreeMap<String, usize>,
    /// Canonical component `(file, component_name)` -> emitted `book.entities` key.
    component_entities: &'a mut BTreeMap<(String, String), String>,
    /// Explicit `@id("...")` values reserved across the graph -> owning `(file, component_name)`.
    reserved_explicit_ids: &'a BTreeMap<String, (String, String)>,
    specialized_entities: &'a mut BTreeMap<(String, String, String), String>,
    entity_source_ids: &'a mut BTreeMap<String, String>,
    hold_source_ids: &'a mut BTreeMap<(usize, String), String>,
    /// Human-readable scene label for diagnostics (alias, name, or index).
    scene_label: String,
    /// Authored instance names seen in this scene -> source element id.
    seen_names: BTreeMap<String, String>,
    /// Effective hold ids seen in this scene (all nesting depths) -> source element id.
    seen_hold_ids: BTreeMap<String, String>,
}

fn expand_palette_value(val: Value) -> Value {
    if let Value::String(ref s) = val {
        let normalized = entity::normalize_hex_str(s);
        if let Some(ramp) = shaded_palette_hex(&normalized) {
            return Value::Array(ramp.into_iter().map(Value::String).collect());
        }
        return Value::String(normalized);
    }
    normalize_hex_value(val)
}

fn eval_style_block_with_props(
    graph: &PcGraph,
    file: &str,
    style: &StyleBlock,
    props: &BTreeMap<String, Expr>,
) -> Vec<(String, Expr)> {
    let raw = graph.flatten_style_block(file, style);
    raw.into_iter()
        .map(|(k, v)| (k, eval_expr_with_props(graph, file, &v, props)))
        .collect()
}

fn is_inline_entity_only_key(k: &str) -> bool {
    matches!(
        k,
        "kind"
            | "shape"
            | "painting"
            | "label"
            | "dots"
            | "count"
            | "color"
            | "ink"
            | "core"
            | "colours"
            | "colors"
            | "material"
            | "solid"
            | "pinBottom"
            | "brush"
            | "spin"
            | "stroke"
            | "runs"
            | "arrows"
            | "flows"
            | "swing"
    ) || (k != "size" && dotwork_brushwork::ALL_PROCEDURAL_PARAM_KEYS.contains(&k))
}

fn is_hold_placement_style_key(k: &str) -> bool {
    matches!(
        k,
        "at" | "size"
            | "depth"
            | "order"
            | "alpha"
            | "visible"
            | "as"
            | "on"
            | "turn"
            | "effects"
            | "follows"
            | "enter"
            | "exit"
            | "change"
            | "transition"
    )
}

/// Lowers either a `Book`-level `Entity` or an inline `Scene` `Entity` element via the single
/// shared [`synthesize_shorthand_painting`] helper.
///
/// When `is_scene_hold` is true, hold-placement style keys (`at`, `size`, `depth`, `order`,
/// `alpha`, `visible`, `as`, `on`, transitions) are skipped so they belong exclusively to the
/// `BookHold` and never leak onto `BookEntity` or double-apply `size`.
fn lower_inline_entity_node(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    is_scene_hold: bool,
) -> BookEntity {
    let empty_props = BTreeMap::new();
    let mut ent = BookEntity::default();
    let mut explicit_kind: Option<String> = None;
    let mut explicit_shape: Option<String> = None;
    let mut explicit_painting: Option<Value> = None;

    for (k, v) in &el.args {
        let ev = eval_expr_with_props(graph, file, v, &empty_props);
        match k.as_str() {
            "kind" => {
                if let Some(s) = ev.as_str_like() {
                    explicit_kind = Some(s.to_string());
                }
            }
            "shape" => {
                if let Some(s) = ev.as_str_like() {
                    explicit_shape = Some(s.to_string());
                }
            }
            "painting" => {
                explicit_painting = Some(resolve_painting_expr(&ev));
            }
            "label" => {
                if let Some(s) = ev.as_str_like() {
                    ent.unknown
                        .insert("label".to_string(), Value::String(s.to_string()));
                }
            }
            "dots" | "count" => {
                if let Some(n) = ev.as_f64().filter(|f| f.is_finite() && *f >= 1.0) {
                    ent.unknown
                        .insert("dots".to_string(), Value::from(n.round() as u64));
                }
            }
            "palette" | "tint" => {
                ent.unknown.insert(
                    "palette".to_string(),
                    expand_palette_value(expr_to_json_value(&ev)),
                );
            }
            other if is_inline_entity_only_key(other) || (!is_scene_hold && other == "size") => {
                let jv = if other == "spin" {
                    normalize_spin_value(expr_to_json_value(&ev))
                } else {
                    expr_to_json_value(&ev)
                };
                ent.unknown.insert(other.to_string(), jv);
            }
            _ => {}
        }
    }

    for style in &el.styles {
        if style.variant_combos.is_empty() {
            for (k, v) in graph.flatten_style_block(file, style) {
                if is_scene_hold && is_hold_placement_style_key(&k) {
                    continue;
                }
                if k == "painting" {
                    ent.unknown.insert(k, resolve_painting_expr(&v));
                    continue;
                }
                if k == "dots" || k == "count" {
                    if let Some(n) = v.as_f64().filter(|f| f.is_finite() && *f >= 1.0) {
                        ent.unknown
                            .insert("dots".to_string(), Value::from(n.round() as u64));
                        continue;
                    }
                }
                let json_v = if k == "spin" {
                    normalize_spin_value(expr_to_json_value(&v))
                } else if k == "palette" || k == "tint" {
                    expand_palette_value(expr_to_json_value(&v))
                } else {
                    expr_to_json_value(&v)
                };
                ent.unknown.insert(k, json_v);
            }
        }
    }

    let mut arrows: Vec<Value> = Vec::new();
    let mut flows: Vec<Value> = Vec::new();
    for ch in &el.children {
        if let ChildNode::Element(cel) = ch {
            if cel.tag == "Arrow" {
                let mut arrow_obj = Map::new();
                if let Some(ref nm) = cel.name {
                    arrow_obj.insert("id".to_string(), Value::String(nm.clone()));
                }
                for (ak, av) in &cel.args {
                    let ev = eval_expr_with_props(graph, file, av, &empty_props);
                    arrow_obj.insert(ak.clone(), timed_prop_json(ak, &ev));
                }
                arrows.push(Value::Object(arrow_obj));
            } else if cel.tag == "Flow" {
                let mut fobj = Map::new();
                for (fk, fv) in &cel.args {
                    let ev = eval_expr_with_props(graph, file, fv, &empty_props);
                    fobj.insert(fk.clone(), timed_prop_json(fk, &ev));
                }
                flows.push(Value::Object(fobj));
            }
        }
    }
    if !arrows.is_empty() {
        ent.unknown.insert("arrows".to_string(), Value::Array(arrows));
    }
    if !flows.is_empty() {
        ent.unknown.insert("flows".to_string(), Value::Array(flows));
    }

    let empty_map = Map::new();
    let kind_ref = explicit_kind
        .as_deref()
        .or_else(|| ent.unknown.get("kind").and_then(Value::as_str));
    if let Some(painting_val) = synthesize_shorthand_painting(
        explicit_painting,
        explicit_shape.as_deref(),
        kind_ref,
        &ent.unknown,
        &empty_map,
    ) {
        let mut main_form = Map::new();
        main_form.insert("painting".to_string(), painting_val);
        // Keep `material` and `pinBottom` at entity root (supported by BOTH Rust `fields.rs`
        // AND stripped cleanly by JS `transitions.ts` without crashing JS `bookOf`).
        for key in ["arrows", "flows", "swing", "runs", "spin", "stroke", "palette", "solid"] {
            if let Some(val) = ent.unknown.remove(key) {
                let norm = if key == "spin" {
                    normalize_spin_value(val)
                } else {
                    val
                };
                main_form.insert(key.to_string(), norm);
            }
        }
        strip_consumed_shorthand_keys(&mut ent.unknown);
        let mut forms_map = Map::new();
        forms_map.insert("main".to_string(), Value::Object(main_form));
        ent.unknown.insert("forms".to_string(), Value::Object(forms_map));
    } else if let Some(k) = explicit_kind {
        ent.unknown.insert("kind".to_string(), Value::String(k));
    }
    ent
}

fn lower_scene_instance(
    graph: &PcGraph,
    file: &str,
    inst: &ElementNode,
    // Same-level holds inherited via `Scene extends` (empty when none); looked up by hold id.
    inherited: &[(String, BookHold)],
    ctx: &mut LowerSceneCtx<'_>,
) -> Result<(String, BookHold, Vec<String>), String> {
    let empty_props = BTreeMap::new();
    // Authored instance names must be unique within one scene (incl. nested holds),
    // even when the instances carry different explicit stable `id:`s.
    if let Some(ref nm) = inst.name {
        if let Some(prev_src) = ctx.seen_names.get(nm) {
            return Err(format!(
                "scene {}: duplicate instance name `{nm}` (element `{}` conflicts with element `{prev_src}`); \
                 instance names must be unique within a scene",
                ctx.scene_label, inst.id
            ));
        }
        ctx.seen_names.insert(nm.clone(), inst.id.clone());
    }

    // Explicit stable `id:` arg (wins, independent of the instance name), else `as alias`, else lowercased tag.
    let explicit_id = match inst.args.iter().find(|(k, _)| k == "id") {
        Some((_, v)) => {
            let resolved = eval_expr_with_props(graph, file, v, &empty_props);
            match resolved.as_str_like().map(str::trim) {
                Some(s) if !s.is_empty() => Some(s.to_string()),
                Some(_) => {
                    return Err(format!(
                        "scene {}: element `{}` (`{}`) has an empty explicit `id`; stable ids must be non-empty strings",
                        ctx.scene_label, inst.id, inst.tag
                    ))
                }
                None => {
                    return Err(format!(
                        "scene {}: element `{}` (`{}`) has a non-string explicit `id`; stable ids must be non-empty strings",
                        ctx.scene_label, inst.id, inst.tag
                    ))
                }
            }
        }
        None => None,
    };
    let hold_id = explicit_id
        .or_else(|| inst.name.clone())
        .unwrap_or_else(|| inst.tag.to_lowercase());

    // Effective hold ids (explicit, alias-derived, or implicit tag-derived, at any nesting depth)
    // must be unique within one scene. Never silently merge or rename.
    if let Some(prev_src) = ctx.seen_hold_ids.get(&hold_id) {
        return Err(format!(
            "scene {}: duplicate hold id `{hold_id}` (element `{}` conflicts with element `{prev_src}`); \
             give each actor a distinct `id:` or instance name",
            ctx.scene_label, inst.id
        ));
    }
    ctx.seen_hold_ids.insert(hold_id.clone(), inst.id.clone());
    let inherited_hold = inherited.iter().find(|(id, _)| id == &hold_id).map(|(_, h)| h);

    ctx.hold_source_ids
        .insert((ctx.scene_idx, hold_id.clone()), inst.id.clone());

    let resolved_comp = graph.resolve_component(file, inst.namespace.as_deref(), &inst.tag);
    let canonical_ent_id = resolved_comp
        .as_ref()
        .and_then(|(_, c)| c.doc.as_ref().and_then(|d| d.string_annotation("id")))
        .unwrap_or_else(|| {
            resolved_comp
                .as_ref()
                .map(|(_, c)| c.name.to_lowercase())
                .unwrap_or_else(|| hold_id.clone())
        });
    let is_legacy_semantic_kind_entity = resolved_comp
        .as_ref()
        .and_then(|(_, c)| c.render.as_ref())
        .is_some_and(|r| {
            r.args.iter().any(|(k, v)| {
                k == "kind"
                    && eval_expr_with_props(graph, file, v, &empty_props)
                        .as_str_like()
                        .is_none_or(|s| dotwork_brushwork::canonical_procedural_shape(s).is_none())
            })
        });
    let is_legacy_kind_entity = resolved_comp
        .as_ref()
        .and_then(|(_, c)| c.render.as_ref())
        .is_some_and(|r| r.args.iter().any(|(k, _)| k == "kind"));

    // Partition instance args into component prop bindings vs. scene hold placement args.
    let declared_props: BTreeSet<String> = resolved_comp
        .as_ref()
        .map(|(_, comp)| {
            let mut set = BTreeSet::new();
            for (ns, p) in comp.all_props() {
                set.insert(p.name.clone());
                if let Some(ns_name) = ns {
                    set.insert(format!("{ns_name}.{}", p.name));
                }
            }
            set
        })
        .unwrap_or_default();

    let mut prop_overrides: BTreeMap<String, Expr> = BTreeMap::new();
    for (k, v) in &inst.args {
        if declared_props.contains(k) {
            let evaluated = eval_expr_with_props(graph, file, v, &empty_props);
            prop_overrides.insert(k.clone(), evaluated);
        }
    }

    // A root-only `override hull { variant calm }` selects a pose (`as:`) without modifying any
    // entity styles/attrs/text, so it shares the canonical entity instead of cloning it.
    let has_structural_overrides = if inst.overrides.is_empty() {
        false
    } else if let Some((ref comp_file, comp)) = resolved_comp {
        let root_name = comp.render.as_ref().and_then(|r| r.name.as_deref());
        let resolved_ov = paperclip::resolve_instance_overrides(
            graph,
            comp_file,
            comp,
            &inst.overrides,
        );
        !resolved_ov.elements.is_empty()
            || !resolved_ov.children.is_empty()
            || inst.overrides.iter().any(|ov| {
                let is_root_target = root_name.is_some()
                    && ov.path.len() == 1
                    && ov.path[0].as_str() == root_name.unwrap_or("");
                !(is_root_target
                    && ov.attrs.is_empty()
                    && ov.styles.is_empty()
                    && ov.text.is_none()
                    && !ov.variants.is_empty())
            })
    } else {
        true
    };

    // Determine the emitted entity key:
    // - No prop or structural `override` specializations -> share the canonical entity keyed by
    //   `(comp_file, comp.name)` across all scenes (preventing cross-scene component replacement
    //   corruption and cross-file collisions while preserving human-readable keys).
    // - With prop or structural `override` specializations -> deduplicate by
    //   `(comp_file, comp.name, fingerprint)` so identical specializations share dot identity.
    let emitted_ent_id = if inst.tag == "Hold" {
        // `Hold <name>(...)` must always resolve to an existing `Book`-level `Entity` (lowered
        // in Pass 1), explicit `of:` target, or inherited hold's entity — even if an `override`
        // block is attached — never silently mint a phantom entity.
        let target = inst
            .args
            .iter()
            .find(|(k, _)| k == "of")
            .and_then(|(_, v)| {
                eval_expr_with_props(graph, file, v, &empty_props)
                    .as_str_like()
                    .map(str::to_string)
            })
            .or_else(|| inherited_hold.and_then(|h| h.of.clone()))
            .unwrap_or_else(|| hold_id.clone());
        if !ctx.entity_index.contains_key(&target) {
            return Err(format!(
                "scene {}: `Hold` (element `{}`) references unknown entity `{target}`",
                ctx.scene_label, inst.id
            ));
        }
        target
    } else if prop_overrides.is_empty() && !has_structural_overrides {
        let is_free = |cand: &str, ctx: &LowerSceneCtx<'_>| {
            !ctx.entity_index.contains_key(cand) && !ctx.reserved_explicit_ids.contains_key(cand)
        };
        let (ent_id, needs_lower) = if let Some((ref comp_file, comp)) = resolved_comp {
            let comp_key = (comp_file.clone(), comp.name.clone());
            if let Some(existing_id) = ctx.component_entities.get(&comp_key) {
                (existing_id.clone(), false)
            } else {
                let has_explicit_id = comp
                    .doc
                    .as_ref()
                    .and_then(|d| d.string_annotation("id"))
                    .is_some();
                let chosen = if has_explicit_id {
                    canonical_ent_id.clone()
                } else {
                    let primary = if !declared_props.is_empty() && !is_legacy_kind_entity {
                        canonical_ent_id.clone()
                    } else {
                        hold_id.clone()
                    };
                    if is_free(&primary, ctx) {
                        primary
                    } else if is_free(&canonical_ent_id, ctx) {
                        canonical_ent_id.clone()
                    } else {
                        let mut suffix = 2usize;
                        let mut cand = format!("{canonical_ent_id}_{suffix}");
                        while !is_free(&cand, ctx) {
                            suffix += 1;
                            cand = format!("{canonical_ent_id}_{suffix}");
                        }
                        cand
                    }
                };
                ctx.component_entities.insert(comp_key, chosen.clone());
                (chosen, true)
            }
        } else if inst.tag == "Entity"
            && inherited_hold.is_some()
            && !inst.args.iter().any(|(k, _)| {
                matches!(k.as_str(), "kind" | "shape" | "painting")
                    || (k != "size"
                        && dotwork_brushwork::ALL_PROCEDURAL_PARAM_KEYS.contains(&k.as_str()))
            })
            && !inst.children.iter().any(|ch| {
                matches!(ch, ChildNode::Element(cel) if matches!(cel.tag.as_str(), "Arrow" | "Flow"))
            })
            && !inst.styles.iter().any(|sb| {
                sb.variant_combos.is_empty()
                    && graph.flatten_style_block(file, sb).iter().any(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "kind"
                                | "shape"
                                | "painting"
                                | "arrows"
                                | "flows"
                                | "swing"
                                | "runs"
                                | "spin"
                        ) || (k != "size"
                            && dotwork_brushwork::ALL_PROCEDURAL_PARAM_KEYS.contains(&k.as_str()))
                    })
            })
        {
            // Placement-only override of an inherited inline `Entity` in `Scene extends`:
            // reuse the ancestor hold's entity identity instead of minting an empty duplicate.
            let base_ent = inherited_hold
                .and_then(|h| h.of.clone())
                .unwrap_or_else(|| hold_id.clone());
            (base_ent, false)
        } else {
            let chosen = if is_free(&hold_id, ctx) {
                hold_id.clone()
            } else {
                let mut suffix = 2usize;
                let mut cand = format!("{hold_id}_{suffix}");
                while !is_free(&cand, ctx) {
                    suffix += 1;
                    cand = format!("{hold_id}_{suffix}");
                }
                cand
            };
            (chosen, true)
        };

        if needs_lower {
            let entity = if let Some((ref comp_file, comp)) = resolved_comp {
                if let Some(ref r) = comp.render {
                    ctx.entity_source_ids.insert(ent_id.clone(), r.id.clone());
                }
                lower_entity_component_with_props(
                    graph,
                    comp_file,
                    comp,
                    &prop_overrides,
                    file,
                    &[],
                )
            } else if inst.tag == "Entity" {
                ctx.entity_source_ids.insert(ent_id.clone(), inst.id.clone());
                lower_inline_entity_node(graph, file, inst, true)
            } else {
                let mut ent = BookEntity::default();
                ent.unknown
                    .insert("kind".to_string(), Value::String(inst.tag.clone()));
                ent
            };
            let idx = ctx.entities.len();
            ctx.entities.push((ent_id.clone(), entity));
            ctx.entity_index.insert(ent_id.clone(), idx);
        }
        ent_id
    } else if let Some((ref comp_file, comp)) = resolved_comp {
        // Compute deterministic fingerprint of effective resolved props + instance `override` blocks
        let mut effective_json = BTreeMap::new();
        for (ns, p) in comp.all_props() {
            let qname = match ns {
                Some(ns_name) => format!("{ns_name}.{}", p.name),
                None => p.name.clone(),
            };
            let expr = prop_overrides
                .get(&qname)
                .or_else(|| prop_overrides.get(&p.name))
                .or(p.default.as_ref());
            if let Some(e) = expr {
                let resolved = eval_expr_with_props(graph, comp_file, e, &empty_props);
                effective_json.insert(qname, expr_to_json_value(&resolved));
            }
        }
        if !inst.overrides.is_empty() {
            let ov_fp: Vec<Value> = inst
                .overrides
                .iter()
                .map(|ov| {
                    let mut m = Map::new();
                    m.insert("path".to_string(), Value::String(ov.path.join(".")));
                    m.insert(
                        "variants".to_string(),
                        Value::Array(ov.variants.iter().map(|v| Value::String(v.clone())).collect()),
                    );
                    let mut attrs = Map::new();
                    for (k, v) in &ov.attrs {
                        let ev = eval_expr_with_props(graph, file, v, &empty_props);
                        attrs.insert(k.clone(), expr_to_json_value(&ev));
                    }
                    m.insert("attrs".to_string(), Value::Object(attrs));
                    let mut styles = Vec::new();
                    for sb in &ov.styles {
                        let mut sm = Map::new();
                        let combos: Vec<String> =
                            sb.variant_combos.iter().map(|c| c.join("+")).collect();
                        sm.insert("v".to_string(), Value::String(combos.join(",")));
                        let mut decls = Map::new();
                        for (k, v) in eval_style_block_with_props(graph, file, sb, &empty_props) {
                            decls.insert(k, expr_to_json_value(&v));
                        }
                        sm.insert("d".to_string(), Value::Object(decls));
                        styles.push(Value::Object(sm));
                    }
                    m.insert("styles".to_string(), Value::Array(styles));
                    Value::Object(m)
                })
                .collect();
            effective_json.insert("__overrides".to_string(), Value::Array(ov_fp));
        }
        let fingerprint =
            serde_json::to_string(&effective_json).unwrap_or_else(|_| hold_id.clone());
        let spec_key = (comp_file.clone(), comp.name.clone(), fingerprint);
        if let Some(existing_id) = ctx.specialized_entities.get(&spec_key) {
            existing_id.clone()
        } else {
            let is_free = |cand: &str, ctx: &LowerSceneCtx<'_>| {
                !ctx.entity_index.contains_key(cand)
                    && !ctx.reserved_explicit_ids.contains_key(cand)
            };
            let mut candidate = if is_free(&hold_id, ctx) {
                hold_id.clone()
            } else {
                format!("{canonical_ent_id}__{hold_id}")
            };
            let mut suffix = 2usize;
            while !is_free(&candidate, ctx) {
                candidate = format!("{canonical_ent_id}__{hold_id}_{suffix}");
                suffix += 1;
            }
            if let Some(ref r) = comp.render {
                ctx.entity_source_ids
                    .insert(candidate.clone(), r.id.clone());
            }
            let entity = lower_entity_component_with_props(
                graph,
                comp_file,
                comp,
                &prop_overrides,
                file,
                &inst.overrides,
            );
            let idx = ctx.entities.len();
            ctx.entities.push((candidate.clone(), entity));
            ctx.entity_index.insert(candidate.clone(), idx);
            ctx.specialized_entities.insert(spec_key, candidate.clone());
            candidate
        }
    } else {
        hold_id.clone()
    };

    // Build `BookHold` from placement args + inline styles + nested children
    let mut hold = BookHold::default();
    if emitted_ent_id != hold_id {
        hold.of = Some(emitted_ent_id.clone());
    }
    let mut transition_props: Vec<(String, Value)> = Vec::new();
    // Explicit pose choices from instance args: `(arg, pose)` (`gliding: true`, `form: "damaged"`).
    let mut explicit_poses: Vec<(String, String)> = Vec::new();

    for (k, v) in &inst.args {
        if declared_props.contains(k) {
            continue;
        }
        let resolved = eval_expr_with_props(graph, file, v, &empty_props);
        match k.as_str() {
            "id" => {}
            "of" if inst.tag == "Hold" => {}
            k if inst.tag == "Entity" && is_inline_entity_only_key(k) => {
                // On a placement-only `Scene extends` inline Entity override, preserve hold-level
                // `dots`/`brush` overrides and map `color` -> `hold.palette` instead of dropping them.
                if inherited_hold.is_some() {
                    if k == "dots" {
                        if let Some(n) = resolved.as_f64().filter(|f| f.is_finite() && *f >= 1.0) {
                            hold.unknown.insert("dots".to_string(), Value::from(n.round() as u64));
                        }
                    } else if k == "brush" {
                        if let Some(n) = resolved.as_f64().filter(|f| f.is_finite()) {
                            hold.unknown.insert("brush".to_string(), Value::from(n));
                        }
                    } else if k == "color" && hold.palette.is_none() {
                        hold.palette = Some(expand_palette_value(expr_to_json_value(&resolved)));
                    }
                }
            }
            "as" => explicit_poses.push(("as".to_string(), pose_name(&resolved, inst, ctx)?)),
            "at" => hold.at = expr_to_pair(&resolved),
            "size" => hold.size = resolved.as_f64(),
            "depth" => hold.depth = resolved.as_f64(),
            "order" => hold.order = resolved.as_f64(),
            "alpha" => hold.alpha = resolved.as_f64(),
            "visible" => {
                if let Expr::Bool(b) = resolved {
                    hold.unknown.insert("visible".to_string(), Value::Bool(b));
                    if !b {
                        hold.alpha = Some(0.0);
                    }
                }
            }
            "on" => hold.on = resolved.as_str_like().map(str::to_string),
            "palette" => hold.palette = Some(expand_palette_value(expr_to_json_value(&resolved))),
            "tint" => {
                hold.palette = Some(expand_palette_value(expr_to_json_value(&resolved)));
            }
            "enter" | "exit" | "change" => {
                transition_props.push((k.clone(), hold_transition_json(graph, file, v, &resolved)));
            }
            other => {
                // Classic Paperclip boolean variant flag (`Her her(gliding: true)`) or exclusive
                // variant group (`Ship hero(form: "damaged")`) -> sets `as`
                // (and legacy `form` only for `kind:` entities like `voyage.pc`)
                if matches!(resolved, Expr::Bool(true)) {
                    let is_bool_variant = resolved_comp.as_ref().is_some_and(|(_, comp)| {
                        comp.variants.iter().any(|var| {
                            matches!(&var.kind, VariantKind::Boolean { name, .. } if name == other)
                        })
                    });
                    if is_bool_variant {
                        explicit_poses.push((other.to_string(), other.to_string()));
                        continue;
                    }
                } else if let Some(chosen_state) = resolved.as_str_like() {
                    let group_states = resolved_comp.as_ref().and_then(|(_, comp)| {
                        comp.variants.iter().find_map(|var| match &var.kind {
                            VariantKind::Exclusive { group, states, .. } if group == other => {
                                Some(states.clone())
                            }
                            _ => None,
                        })
                    });
                    if let Some(states) = group_states {
                        if !states.iter().any(|s| s == chosen_state) {
                            return Err(format!(
                                "scene {}: `{}` (element `{}`) sets variant group `{other}` to unknown state \
                                 \"{chosen_state}\"; expected one of: {}",
                                ctx.scene_label,
                                inst.tag,
                                inst.id,
                                states.join(", ")
                            ));
                        }
                        explicit_poses.push((other.to_string(), chosen_state.to_string()));
                        continue;
                    }
                }
                hold.unknown
                    .insert(other.to_string(), expr_to_json_value(&resolved));
            }
        }
    }

    for style in &inst.styles {
        if style.variant_combos.is_empty() {
            for (k, v) in eval_style_block_with_props(graph, file, style, &empty_props) {
                match k.as_str() {
                    "as" => explicit_poses.push(("as".to_string(), pose_name(&v, inst, ctx)?)),
                    "at" => hold.at = expr_to_pair(&v),
                    "size" => hold.size = v.as_f64(),
                    "depth" => hold.depth = v.as_f64(),
                    "order" => hold.order = v.as_f64(),
                    "alpha" => hold.alpha = v.as_f64(),
                    "on" => hold.on = v.as_str_like().map(str::to_string),
                    "palette" | "tint" => {
                        hold.palette = Some(expand_palette_value(expr_to_json_value(&v)));
                    }
                    "enter" | "exit" | "change" => {
                        let json = hold_transition_json(graph, file, &v, &v);
                        transition_props.push((k, json));
                    }
                    other => {
                        if inst.tag == "Entity" && is_inline_entity_only_key(other) {
                            if inherited_hold.is_some() {
                                if other == "dots" {
                                    if let Some(n) = v.as_f64().filter(|f| f.is_finite() && *f >= 1.0) {
                                        hold.unknown.insert("dots".to_string(), Value::from(n.round() as u64));
                                    }
                                } else if other == "brush" {
                                    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
                                        hold.unknown.insert("brush".to_string(), Value::from(n));
                                    }
                                } else if other == "color" && hold.palette.is_none() {
                                    hold.palette = Some(expand_palette_value(expr_to_json_value(&v)));
                                }
                            }
                            continue;
                        }
                        hold.unknown
                            .insert(other.to_string(), expr_to_json_value(&v));
                    }
                }
            }
        }
    }

    // `visible: false` always wins over any `alpha:` arg or `style { alpha }` on the same hold.
    if hold.unknown.get("visible") == Some(&Value::Bool(false)) {
        hold.alpha = Some(0.0);
    }

    // Pose selection. A Brushwork hold shows exactly one form, so at most one explicit choice may
    // be made per instance; compound multi-axis poses (e.g. `stormy` AND `v180` at once) have no
    // single-form lowering and are rejected instead of silently picking the last one.
    //   1. explicit choices (`v180: true`, `form: "damaged"`, `as: "lifting"` arg or inline style)
    //   2. `override root { variant stormy }` (must agree with any explicit choice)
    //   3. else keep the pose of the inherited (`Scene extends`) hold, if it has one
    //   4. else (non-legacy only) the implicit default: the sole exclusive group's `initial`
    //      (explicit `default` or first state), or `main` when only boolean variants exist.
    if explicit_poses.iter().any(|(_, p)| p != &explicit_poses[0].1) {
        let listed: Vec<String> = explicit_poses
            .iter()
            .map(|(arg, pose)| {
                if arg == pose {
                    format!("`{arg}: true`")
                } else {
                    format!("`{arg}: \"{pose}\"`")
                }
            })
            .collect();
        return Err(format!(
            "scene {}: `{}` (element `{}`) selects multiple variant poses at once ({}); a Brushwork \
             sprite shows one form at a time, so pick exactly one",
            ctx.scene_label,
            inst.tag,
            inst.id,
            listed.join(", ")
        ));
    }
    let mut chosen_pose: Option<String> = explicit_poses.pop().map(|(_, pose)| pose);

    if !inst.overrides.is_empty() {
        if let Some((ref comp_file, comp)) = resolved_comp {
            let resolved_ov = paperclip::resolve_instance_overrides(
                graph,
                comp_file,
                comp,
                &inst.overrides,
            );
            let mut ov_poses: Vec<String> = Vec::new();
            for v in &resolved_ov.root_variants {
                let is_pose = comp.variants.iter().any(|vd| match &vd.kind {
                    VariantKind::Boolean { name, .. } => name == v,
                    VariantKind::Exclusive { states, .. } => states.iter().any(|s| s == v),
                });
                if is_pose && !ov_poses.contains(v) {
                    ov_poses.push(v.clone());
                }
            }
            if ov_poses.len() > 1 {
                return Err(format!(
                    "scene {}: `{}` (element `{}`) activates multiple variant poses via `override` ({}); \
                     a Brushwork sprite shows one form at a time, so activate exactly one",
                    ctx.scene_label,
                    inst.tag,
                    inst.id,
                    ov_poses.join(", ")
                ));
            }
            match (chosen_pose.as_ref(), ov_poses.pop()) {
                (Some(explicit), Some(ov)) if explicit != &ov => {
                    return Err(format!(
                        "scene {}: `{}` (element `{}`) selects pose \"{explicit}\" but its `override` \
                         activates \"{ov}\"; a Brushwork sprite shows one form at a time, so pick one",
                        ctx.scene_label, inst.tag, inst.id
                    ));
                }
                (None, ov) => chosen_pose = ov,
                _ => {}
            }
        }
    }
    let inherits_pose = inherited_hold
        .is_some_and(|h| h.as_form.is_some() || h.unknown.contains_key("as"));

    if let Some(pose) = chosen_pose {
        if is_legacy_semantic_kind_entity {
            hold.unknown
                .insert("form".to_string(), Value::String(pose.clone()));
        }
        hold.as_form = Some(pose);
    } else if !is_legacy_kind_entity && !inherits_pose {
        // Always bind `as` for multi-form components so `serde_json::Map` alphabetical key
        // ordering on `forms` can never make `said.js` pick an arbitrary pose.
        if let Some((_, comp)) = resolved_comp.as_ref().filter(|(_, c)| !c.variants.is_empty()) {
            let initials: Vec<(&String, &String)> = comp
                .variants
                .iter()
                .filter_map(|vd| match &vd.kind {
                    VariantKind::Exclusive { group, initial, .. } => Some((group, initial)),
                    VariantKind::Boolean { .. } => None,
                })
                .collect();
            let default_pose = match initials.as_slice() {
                [] => "main".to_string(),
                [(_, initial)] => (*initial).clone(),
                many => {
                    // Several exclusive groups: no single default form exists.
                    let groups: Vec<String> =
                        many.iter().map(|(g, i)| format!("`{g}` (default `{i}`)")).collect();
                    return Err(format!(
                        "scene {}: `{}` (element `{}`) declares several exclusive variant groups ({}) \
                         but selects none; a Brushwork sprite shows one form at a time, so pass \
                         exactly one explicit choice",
                        ctx.scene_label,
                        inst.tag,
                        inst.id,
                        groups.join(", ")
                    ));
                }
            };
            hold.as_form = Some(default_pose);
        }
    }

    if !transition_props.is_empty() {
        hold.transition = Some(build_node_transition_config(&transition_props));
    }

    // Nested `Effect(...)` behavior children, `omit`/`Remove` child prunes, AND nested held child actors
    let mut child_holds = Vec::new();
    let mut effects = Vec::new();
    let mut removed_child_ids: Vec<String> = Vec::new();
    for ch in &inst.children {
        if let ChildNode::Element(ch_el) = ch {
            if ch_el.tag == "Remove" {
                if let Some((_, id_expr)) = ch_el.args.iter().find(|(k, _)| k == "id") {
                    if let Some(rem_id) =
                        eval_expr_with_props(graph, file, id_expr, &empty_props).as_str_like()
                    {
                        removed_child_ids.push(rem_id.to_string());
                        remove_hold_recursive(&mut child_holds, rem_id);
                    }
                }
            } else if ch_el.tag == "Effect" {
                let mut eobj = Map::new();
                for (ek, ev) in &ch_el.args {
                    eobj.insert(
                        ek.clone(),
                        timed_prop_json(
                            ek,
                            &eval_expr_with_props(graph, file, ev, &empty_props),
                        ),
                    );
                }
                for s in &ch_el.styles {
                    if s.variant_combos.is_empty() {
                        for (ek, ev) in eval_style_block_with_props(graph, file, s, &empty_props) {
                            let val = timed_prop_json(&ek, &ev);
                            eobj.insert(ek, val);
                        }
                    }
                }
                effects.push(Value::Object(eobj));
            } else if inst.tag == "Entity" && matches!(ch_el.tag.as_str(), "Arrow" | "Flow") {
                // Already lowered into the inline `Entity`'s `forms.main`; never duplicate as a child hold.
            } else {
                let inherited_children = inherited_hold
                    .and_then(|h| h.children.as_ref())
                    .map_or(&[][..], |kl| kl.0.as_slice());
                let (ch_id, ch_hold, sub_removed) =
                    lower_scene_instance(graph, file, ch_el, inherited_children, ctx)?;
                removed_child_ids.extend(sub_removed);
                child_holds.push((ch_id, ch_hold));
            }
        }
    }
    if !effects.is_empty() {
        hold.unknown
            .insert("effects".to_string(), Value::Array(effects));
    }
    if !child_holds.is_empty() {
        hold.children = Some(KeyedList(child_holds));
    }

    Ok((hold_id, hold, removed_child_ids))
}


fn lower_backplate(graph: &PcGraph, file: &str, el: &ElementNode) -> BookBackplate {
    let mut bp = BookBackplate {
        id: el.name.clone().unwrap_or_else(|| "backplate".to_string()),
        label: None,
        role: None,
        image_url: None,
        asset: None,
        parent: None,
        color: None,
        width: None,
        height: None,
        depth: 0.2,
        size: 1.0,
        parallax: None,
        parallax_duration: None,
        drift: None,
        sway: None,
        pulse: None,
        wrap: None,
        opacity: None,
        visible: None,
        bbox: None,
        unknown: Map::new(),
    };
    for (k, v) in &el.args {
        let resolved = graph.resolve_expr(file, v);
        match k.as_str() {
            "id" => {
                if let Some(s) = resolved.as_str_like() {
                    bp.id = s.to_string();
                }
            }
            "label" => bp.label = resolved.as_str_like().map(str::to_string),
            "role" => bp.role = resolved.as_str_like().map(str::to_string),
            "imageUrl" | "image_url" | "image" => {
                bp.image_url = resolved.as_str_like().map(str::to_string)
            }
            "asset" => bp.asset = resolved.as_str_like().map(str::to_string),
            "parent" => bp.parent = resolved.as_str_like().map(str::to_string),
            // Seconds, like `duration`: `6500ms` -> 6.5, plain numbers as written.
            "parallaxDuration" | "parallax_duration" => {
                bp.parallax_duration = expr_to_seconds(&resolved).or_else(|| resolved.as_f64())
            }
            "color" => bp.color = resolved.as_str_like().map(str::to_string),
            "width" => bp.width = resolved.as_f64(),
            "height" => bp.height = resolved.as_f64(),
            "depth" => bp.depth = resolved.as_f64().unwrap_or(bp.depth),
            "size" => bp.size = resolved.as_f64().unwrap_or(bp.size),
            "parallax" => bp.parallax = expr_to_pair(&resolved),
            "drift" => bp.drift = expr_to_pair(&resolved),
            "sway" => bp.sway = Some(expr_to_json_value(&resolved)),
            "pulse" => bp.pulse = Some(expr_to_json_value(&resolved)),
            "wrap" => {
                if let Expr::Bool(b) = resolved {
                    bp.wrap = Some(b);
                }
            }
            "opacity" => bp.opacity = resolved.as_f64(),
            "visible" => {
                if let Expr::Bool(b) = resolved {
                    bp.visible = Some(b);
                }
            }
            other => {
                bp.unknown
                    .insert(other.to_string(), expr_to_json_value(&resolved));
            }
        }
    }
    bp
}

#[allow(clippy::too_many_arguments)]
fn lower_backplate_tree(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    parent_id: Option<&str>,
    parent_eff_size: f64,
    seen_ids: &mut BTreeSet<String>,
    backplates: &mut Vec<BookBackplate>,
    source_ids: &mut Vec<String>,
    parent_ids: &mut Vec<Option<String>>,
) -> Result<(), String> {
    let mut bp = lower_backplate(graph, file, el);
    if !seen_ids.insert(bp.id.clone()) {
        return Err(format!("duplicate backplate id `{}` in `{file}`", bp.id));
    }
    let eff_size = if let Some(pid) = parent_id {
        let s = (parent_eff_size * bp.size * 1e6).round() / 1e6;
        bp.size = s;
        bp.parent = Some(pid.to_string());
        s
    } else {
        bp.size
    };
    let this_id = bp.id.clone();
    backplates.push(bp);
    source_ids.push(el.id.clone());
    parent_ids.push(parent_id.map(str::to_string));

    for ch in &el.children {
        if let ChildNode::Element(sub) = ch {
            if sub.tag != "Backplate" {
                return Err(format!(
                    "`Backplate` `{this_id}` may only contain nested `Backplate` children, found `{}`",
                    sub.tag
                ));
            }
            lower_backplate_tree(
                graph,
                file,
                sub,
                Some(&this_id),
                eff_size,
                seen_ids,
                backplates,
                source_ids,
                parent_ids,
            )?;
        }
    }
    Ok(())
}

fn remove_hold_recursive(holds: &mut Vec<(String, BookHold)>, target_id: &str) {
    holds.retain(|(id, _)| id != target_id);
    for (_, hold) in holds.iter_mut() {
        if let Some(ref mut children) = hold.children {
            remove_hold_recursive(&mut children.0, target_id);
        }
    }
}

/// Explicit `as:` pose name (instance arg or inline style); must be a non-empty string.
fn pose_name(v: &Expr, inst: &ElementNode, ctx: &LowerSceneCtx<'_>) -> Result<String, String> {
    match v.as_str_like().map(str::trim) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(format!(
            "scene {}: `{}` (element `{}`) has a non-string or empty `as`; poses are named strings",
            ctx.scene_label, inst.tag, inst.id
        )),
    }
}

fn merge_hold(dst: &mut BookHold, src: BookHold, removed_children: &[String]) {
    let dst_was_hidden = dst.unknown.get("visible") == Some(&Value::Bool(false));
    let src_visible = src.unknown.get("visible").and_then(Value::as_bool);
    let src_had_alpha = src.alpha.is_some();

    if src.at.is_some() {
        dst.at = src.at;
    }
    if src.size.is_some() {
        dst.size = src.size;
    }
    if src.depth.is_some() {
        dst.depth = src.depth;
    }
    if src.order.is_some() {
        dst.order = src.order;
    }
    if src.alpha.is_some() {
        dst.alpha = src.alpha;
    }
    if src.as_form.is_some() {
        dst.as_form = src.as_form;
    }
    dst.of = src.of;
    if src.on.is_some() {
        dst.on = src.on;
    }
    if src.palette.is_some() {
        dst.palette = src.palette;
    }
    if let Some(src_tr) = src.transition {
        match dst.transition.as_mut() {
            Some(dst_tr) => {
                if src_tr.enter.is_some() {
                    dst_tr.enter = src_tr.enter;
                }
                if src_tr.exit.is_some() {
                    dst_tr.exit = src_tr.exit;
                }
                if src_tr.change.is_some() {
                    dst_tr.change = src_tr.change;
                }
            }
            None => dst.transition = Some(src_tr),
        }
    }
    if !removed_children.is_empty() {
        if let Some(ref mut dst_children) = dst.children {
            for rem in removed_children {
                remove_hold_recursive(&mut dst_children.0, rem);
            }
        }
    }
    if let Some(src_children) = src.children {
        let mut merged: Vec<(String, BookHold)> = dst
            .children
            .take()
            .map(|kl| kl.0)
            .unwrap_or_default();
        for (cid, ch) in src_children.0 {
            if let Some((_, existing)) = merged.iter_mut().find(|(id, _)| id == &cid) {
                merge_hold(existing, ch, removed_children);
            } else {
                merged.push((cid, ch));
            }
        }
        dst.children = Some(KeyedList(merged));
    }
    if !src.unknown.contains_key("of") {
        dst.unknown.remove("of");
    }
    for (k, v) in src.unknown {
        dst.unknown.insert(k, v);
    }
    // Enforce `visible` precedence after inheritance merge:
    // - An effective `visible: false` always keeps `alpha = 0.0` even if an override only set `alpha`.
    // - Explicitly overriding `visible: true` on a base-hidden hold clears the synthetic `alpha = 0.0`
    //   when the override did not specify its own `alpha`.
    match dst.unknown.get("visible").and_then(Value::as_bool) {
        Some(false) => {
            dst.alpha = Some(0.0);
        }
        Some(true) if dst_was_hidden && src_visible == Some(true) && !src_had_alpha => {
            dst.alpha = None;
        }
        _ => {}
    }
}

fn expr_to_pair(expr: &Expr) -> Option<[f64; 2]> {
    if let Expr::List(items) = expr {
        if items.len() == 2 {
            return Some([items[0].as_f64()?, items[1].as_f64()?]);
        }
    }
    None
}

fn parse_hex_rgb_array(hex: &str) -> Option<Value> {
    let normalized = entity::normalize_hex_str(hex);
    let digits = normalized.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
    let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
    let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
    Some(Value::Array(vec![
        Value::from(r),
        Value::from(g),
        Value::from(b),
    ]))
}

