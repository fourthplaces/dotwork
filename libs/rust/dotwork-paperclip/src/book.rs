//! `target dotwork/brushwork` lowerer: lowers `.pc` Brushwork scenes, 3D spheres/landscapes,
//! particle flows & drawn arrows, multi-form characters (`variant form = ...`), `Scene extends`
//! inheritance, backplates, and `Enter / Change / Exit` transitions into canonical
//! `dotwork_runtime::schema::book::BookDocument`.

use std::collections::{BTreeMap, BTreeSet};

use dotwork_runtime::schema::book::{
    BookBackplate, BookDocument, BookEntity, BookHold, BookScene, ChangeTransition,
    NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};
use dotwork_runtime::schema::document::{ParamTarget, PublicInterface, PublicParam, PublicRole};
use dotwork_runtime::schema::keyed::KeyedList;
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::eval::{eval_expr_with_props, shaded_palette_hex};
use paperclip::semantic::PcGraph;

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
            _ => {}
        }
    }

    // Collect color tokens (local + imported) into `book.palette`
    let mut palette = Map::new();
    for tok in &doc.tokens {
        let resolved = graph.resolve_expr(&graph.entry, &tok.value);
        if let Expr::HexColor(hex) = resolved {
            palette.insert(tok.name.clone(), Value::String(hex));
        }
    }
    for imp in &doc.imports {
        if let Some((imp_file, imp_doc)) = graph.resolve_import_doc(&graph.entry, &imp.namespace) {
            for tok in &imp_doc.tokens {
                if tok.is_public {
                    let resolved = graph.resolve_expr(&imp_file, &tok.value);
                    if let Expr::HexColor(hex) = resolved {
                        palette.insert(tok.name.clone(), Value::String(hex));
                    }
                }
            }
        }
    }

    let mut entities: Vec<(String, BookEntity)> = Vec::new();
    let mut entity_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut specialized_entities: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut entity_source_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut hold_source_ids: BTreeMap<(usize, String), String> = BTreeMap::new();
    let mut scene_source_ids: Vec<String> = Vec::new();
    let mut scene_aliases: Vec<Option<String>> = Vec::new();
    let mut scenes: Vec<BookScene> = Vec::new();
    let mut scenes_by_alias: BTreeMap<String, BookScene> = BTreeMap::new();
    let mut backplates: Vec<BookBackplate> = Vec::new();
    let mut backplate_source_ids: Vec<String> = Vec::new();

    for child in &render.children {
        let ChildNode::Element(el) = child else {
            continue;
        };
        match el.tag.as_str() {
            "Backplate" => {
                backplates.push(lower_backplate(graph, &graph.entry, el));
                backplate_source_ids.push(el.id.clone());
            }
            "Scene" => {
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
                                    holds_vec.retain(|(id, _)| id != rem_id);
                                }
                            }
                            continue;
                        }
                        // Inherited (`Scene extends`) holds are not in `seen_hold_ids`, so exactly one
                        // override per inherited id merges; a second one in this scene errors.
                        let (ent_id, hold) =
                            lower_scene_instance(graph, &graph.entry, inst, &holds_vec, &mut ctx)?;
                        if let Some((_, existing)) = holds_vec.iter_mut().find(|(id, _)| id == &ent_id)
                        {
                            merge_hold(existing, hold);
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
            _ => {}
        }
    }

    let mut unknown = Map::new();
    if let Some(t) = book_title_explicit {
        unknown.insert("title".to_string(), Value::String(t));
    }
    if book_transparent {
        unknown.insert("transparent".to_string(), Value::Bool(true));
    }
    for style in &render.styles {
        if style.variant_combos.is_empty() {
            for (k, v) in graph.flatten_style_block(&graph.entry, style) {
                unknown.insert(k, expr_to_json_value(&v));
            }
        }
    }
    if !changes_map.is_empty() {
        unknown.insert("changes".to_string(), Value::Object(changes_map));
    }
    if let Some(ch) = book_change {
        unknown.insert("change".to_string(), Value::String(ch));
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
    })
}

struct LowerSceneCtx<'a> {
    scene_idx: usize,
    entities: &'a mut Vec<(String, BookEntity)>,
    entity_index: &'a mut BTreeMap<String, usize>,
    specialized_entities: &'a mut BTreeMap<(String, String), String>,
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
        if let Some(ramp) = shaded_palette_hex(s) {
            return Value::Array(ramp.into_iter().map(Value::String).collect());
        }
    }
    val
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

fn lower_scene_instance(
    graph: &PcGraph,
    file: &str,
    inst: &ElementNode,
    // Same-level holds inherited via `Scene extends` (empty when none); looked up by hold id.
    inherited: &[(String, BookHold)],
    ctx: &mut LowerSceneCtx<'_>,
) -> Result<(String, BookHold), String> {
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

    // Determine the emitted entity key:
    // - No prop or `override` specializations -> share the canonical entity (`canonical_ent_id`) across all scenes.
    // - With prop or `override` specializations -> deduplicate by `(canonical_ent_id, fingerprint)`
    //   so identical specializations across scenes keep identical dot identity for morphing!
    let emitted_ent_id = if prop_overrides.is_empty() && inst.overrides.is_empty() {
        let has_explicit_id = resolved_comp
            .as_ref()
            .and_then(|(_, c)| c.doc.as_ref().and_then(|d| d.string_annotation("id")))
            .is_some();
        let ent_id = if has_explicit_id || (!declared_props.is_empty() && !is_legacy_kind_entity) {
            canonical_ent_id.clone()
        } else {
            hold_id.clone()
        };

        if !ctx.entity_index.contains_key(&ent_id) {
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
                    &inst.overrides,
                )
            } else {
                let mut ent = BookEntity::default();
                let mut kind = inst.tag.clone();
                if inst.tag == "Entity" {
                    ctx.entity_source_ids.insert(ent_id.clone(), inst.id.clone());
                    for (k, v) in &inst.args {
                        let ev = eval_expr_with_props(graph, file, v, &empty_props);
                        match k.as_str() {
                            "kind" => {
                                if let Some(s) = ev.as_str_like() {
                                    kind = s.to_string();
                                }
                            }
                            "label" => {
                                if let Some(s) = ev.as_str_like() {
                                    ent.unknown.insert("label".to_string(), Value::String(s.to_string()));
                                }
                            }
                            "dots" => {
                                if let Some(n) = ev.as_f64() {
                                    ent.unknown.insert("dots".to_string(), Value::from(n));
                                }
                            }
                            _ => {}
                        }
                    }
                    for style in &inst.styles {
                        if style.variant_combos.is_empty() {
                            for (k, v) in graph.flatten_style_block(file, style) {
                                let json_v = expand_palette_value(expr_to_json_value(&v));
                                ent.unknown.insert(k, json_v);
                            }
                        }
                    }
                    let mut arrows: Vec<Value> = Vec::new();
                    for ch in &inst.children {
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
                            }
                        }
                    }
                    if !arrows.is_empty() {
                        ent.unknown.insert("arrows".to_string(), Value::Array(arrows));
                    }
                }
                ent.unknown.insert("kind".to_string(), Value::String(kind));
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
        let spec_key = (canonical_ent_id.clone(), fingerprint);
        if let Some(existing_id) = ctx.specialized_entities.get(&spec_key) {
            existing_id.clone()
        } else {
            let mut candidate = if !ctx.entity_index.contains_key(&hold_id) {
                hold_id.clone()
            } else {
                format!("{canonical_ent_id}__{hold_id}")
            };
            let mut suffix = 2usize;
            while ctx.entity_index.contains_key(&candidate) {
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
        hold.unknown
            .insert("of".to_string(), Value::String(emitted_ent_id.clone()));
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
            "as" => explicit_poses.push(("as".to_string(), pose_name(&resolved, inst, ctx)?)),
            "at" => hold.at = expr_to_pair(&resolved),
            "size" => hold.size = resolved.as_f64(),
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
                    "on" => hold.on = v.as_str_like().map(str::to_string),
                    "palette" | "tint" => {
                        hold.palette = Some(expand_palette_value(expr_to_json_value(&v)));
                    }
                    "enter" | "exit" | "change" => {
                        let json = hold_transition_json(graph, file, &v, &v);
                        transition_props.push((k, json));
                    }
                    other => {
                        hold.unknown
                            .insert(other.to_string(), expr_to_json_value(&v));
                    }
                }
            }
        }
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
    let inherits_pose = inherited_hold.is_some_and(|h| h.unknown.contains_key("as"));

    if let Some(pose) = chosen_pose {
        if is_legacy_kind_entity {
            hold.unknown
                .insert("form".to_string(), Value::String(pose.clone()));
        }
        hold.unknown.insert("as".to_string(), Value::String(pose));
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
            hold.unknown.insert("as".to_string(), Value::String(default_pose));
        }
    }

    if !transition_props.is_empty() {
        hold.transition = Some(build_node_transition_config(&transition_props));
    }

    // Nested `Effect(...)` behavior children AND nested held child actors (e.g. `Her` riding on `Boat`)
    let mut child_holds = Vec::new();
    let mut effects = Vec::new();
    for ch in &inst.children {
        if let ChildNode::Element(ch_el) = ch {
            if ch_el.tag == "Effect" {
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
            } else {
                let inherited_children = inherited_hold
                    .and_then(|h| h.children.as_ref())
                    .map_or(&[][..], |kl| kl.0.as_slice());
                let (ch_id, ch_hold) =
                    lower_scene_instance(graph, file, ch_el, inherited_children, ctx)?;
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

    Ok((hold_id, hold))
}

fn is_brushwork_form_key(k: &str) -> bool {
    matches!(
        k,
        "painting"
            | "thread"
            | "only"
            | "body"
            | "spin"
            | "still"
            | "stroke"
            | "runs"
            | "solid"
            | "palette"
    )
}

fn is_thread_prop_key(k: &str) -> bool {
    matches!(
        k,
        "palette"
            | "width"
            | "speed"
            | "shimmer"
            | "loop"
            | "sparks"
            | "sparkCount"
            | "dotMin"
            | "dotMax"
            | "alphaMin"
            | "alphaMax"
    )
}

fn lower_entity_component_with_props(
    graph: &PcGraph,
    file: &str,
    comp: &ComponentDecl,
    prop_overrides: &BTreeMap<String, Expr>,
    caller_file: &str,
    inst_overrides: &[OverrideNode],
) -> BookEntity {
    let mut ent = BookEntity::default();
    let mut transition_props: Vec<(String, Value)> = Vec::new();
    let is_legacy_kind = comp
        .render
        .as_ref()
        .is_some_and(|r| r.args.iter().any(|(k, _)| k == "kind"));
    let is_thread_elem = comp.render.as_ref().is_some_and(|r| r.tag == "Thread");

    // Resolve instance-scoped `override <path> { ... }` blocks by AST element id.
    let mut overrides_by_el_id: BTreeMap<String, paperclip::ResolvedNodeOverride> = BTreeMap::new();
    if !inst_overrides.is_empty() {
        let parts = paperclip::collect_overridable_parts(graph, file, comp);
        let resolved_ov = paperclip::resolve_instance_overrides(graph, file, comp, inst_overrides);
        for part in parts {
            if let Some(node_ov) = resolved_ov.elements.get(&part.field_name) {
                overrides_by_el_id.insert(part.element_id, node_ov.clone());
            }
        }
    }

    // Build effective prop bindings (`comp.all_props()` defaults overlaid with instance overrides).
    let mut prop_bindings: BTreeMap<String, Expr> = BTreeMap::new();
    let empty_props = BTreeMap::new();
    for (ns, prop) in comp.all_props() {
        let qname = match ns {
            Some(ns_name) => format!("{ns_name}.{}", prop.name),
            None => prop.name.clone(),
        };
        let bound_expr = prop_overrides
            .get(&qname)
            .or_else(|| prop_overrides.get(&prop.name))
            .cloned()
            .or_else(|| {
                prop.default
                    .as_ref()
                    .map(|d| eval_expr_with_props(graph, file, d, &empty_props))
            });
        if let Some(expr) = bound_expr {
            prop_bindings.insert(qname, expr.clone());
            prop_bindings.entry(prop.name.clone()).or_insert(expr.clone());
            // Legacy `kind:` entities (e.g. `voyage.pc`) may still carry direct prop defaults on BookEntity.
            if is_legacy_kind {
                ent.unknown
                    .insert(prop.name.clone(), expr_to_json_value(&expr));
            }
        }
    }

    if let Some(ref render) = comp.render {
        let mut base_form = Map::new();
        let mut base_thread = Map::new();
        let root_ov = overrides_by_el_id.get(&render.id);

        // Root element args (`label`, `dots`, or legacy `kind`, `painting`, `source`)
        let mut apply_root_arg = |k: &str, resolved: &Expr| {
            if k == "painting" {
                let pval = resolve_painting_expr(resolved);
                if is_legacy_kind {
                    ent.unknown.insert(k.to_string(), pval);
                } else {
                    base_form.insert(k.to_string(), pval);
                }
            } else if k == "palette" || k == "tint" {
                let pval = expand_palette_value(expr_to_json_value(resolved));
                if is_legacy_kind {
                    ent.unknown.insert("palette".to_string(), pval);
                } else {
                    base_form.insert("palette".to_string(), pval);
                }
            } else {
                ent.unknown.insert(k.to_string(), expr_to_json_value(resolved));
            }
        };
        for (k, v) in &render.args {
            let resolved = eval_expr_with_props(graph, file, v, &prop_bindings);
            apply_root_arg(k, &resolved);
        }
        if let Some(rov) = root_ov {
            for (k, v) in &rov.attrs {
                let resolved = eval_expr_with_props(graph, caller_file, v, &empty_props);
                apply_root_arg(k, &resolved);
            }
        }

        let mut root_styles: Vec<(&str, &StyleBlock, bool)> =
            render.styles.iter().map(|s| (file, s, true)).collect();
        if let Some(rov) = root_ov {
            for s in &rov.styles {
                root_styles.push((caller_file, s, false));
            }
        }

        // Base style -> entity properties + base form (or Thread) properties
        for (style_file, style, use_comp_props) in &root_styles {
            if style.variant_combos.is_empty() {
                let bindings_ref = if *use_comp_props { &prop_bindings } else { &empty_props };
                for (k, v) in eval_style_block_with_props(graph, style_file, style, bindings_ref) {
                    if matches!(k.as_str(), "enter" | "exit" | "change") {
                        let json = hold_transition_json(graph, style_file, &v, &v);
                        transition_props.push((k, json));
                    } else if is_thread_elem && is_thread_prop_key(&k) {
                        let val = if k == "palette" {
                            expand_palette_value(expr_to_json_value(&v))
                        } else {
                            expr_to_json_value(&v)
                        };
                        base_thread.insert(k, val);
                    } else if k == "painting" {
                        let pval = resolve_painting_expr(&v);
                        if is_legacy_kind {
                            ent.unknown.insert(k, pval);
                        } else {
                            base_form.insert(k, pval);
                        }
                    } else if k == "palette" || k == "tint" {
                        let pval = expand_palette_value(expr_to_json_value(&v));
                        if is_legacy_kind {
                            ent.unknown.insert("palette".to_string(), pval);
                        } else {
                            base_form.insert("palette".to_string(), pval);
                        }
                    } else if !is_legacy_kind && is_brushwork_form_key(&k) {
                        base_form.insert(k, expr_to_json_value(&v));
                    } else {
                        ent.unknown.insert(k, expr_to_json_value(&v));
                    }
                }
            }
        }
        if is_thread_elem && !base_thread.is_empty() {
            base_form.insert("thread".to_string(), Value::Object(base_thread.clone()));
        }

        // Collect variant poses (`variant gliding`, `variant surge`, `variant form = a | b`) -> `forms`
        let mut variant_order: Vec<String> = Vec::new();
        let mut variant_forms: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        for variant in &comp.variants {
            match &variant.kind {
                VariantKind::Exclusive {
                    group,
                    states,
                    initial,
                    ..
                } => {
                    if is_legacy_kind && group == "form" {
                        ent.unknown
                            .insert("defaultForm".to_string(), Value::String(initial.clone()));
                    }
                    for st in states {
                        if !variant_forms.contains_key(st) {
                            variant_order.push(st.clone());
                            variant_forms.insert(st.clone(), Map::new());
                        }
                        let form_obj = variant_forms.get_mut(st).unwrap();
                        let mut v_thread = if is_thread_elem {
                            base_thread.clone()
                        } else {
                            Map::new()
                        };
                        let mut touched_thread = false;
                        for (style_file, style, use_comp_props) in &root_styles {
                            if style
                                .variant_combos
                                .iter()
                                .any(|c| c.len() == 1 && c[0] == *st)
                            {
                                let bindings_ref =
                                    if *use_comp_props { &prop_bindings } else { &empty_props };
                                for (k, v) in eval_style_block_with_props(
                                    graph,
                                    style_file,
                                    style,
                                    bindings_ref,
                                ) {
                                    if is_thread_elem && is_thread_prop_key(&k) {
                                        let val = if k == "palette" {
                                            expand_palette_value(expr_to_json_value(&v))
                                        } else {
                                            expr_to_json_value(&v)
                                        };
                                        v_thread.insert(k, val);
                                        touched_thread = true;
                                    } else {
                                        let val = if k == "painting" {
                                            resolve_painting_expr(&v)
                                        } else if k == "palette" || k == "tint" {
                                            expand_palette_value(expr_to_json_value(&v))
                                        } else {
                                            expr_to_json_value(&v)
                                        };
                                        let out_k = if k == "tint" { "palette".to_string() } else { k };
                                        form_obj.insert(out_k, val);
                                    }
                                }
                            }
                        }
                        if is_thread_elem && (touched_thread || !v_thread.is_empty()) {
                            form_obj.insert("thread".to_string(), Value::Object(v_thread));
                        }
                    }
                }
                VariantKind::Boolean { name, .. } => {
                    if !variant_forms.contains_key(name) {
                        variant_order.push(name.clone());
                        variant_forms.insert(name.clone(), Map::new());
                    }
                    let form_obj = variant_forms.get_mut(name).unwrap();
                    let mut v_thread = if is_thread_elem {
                        base_thread.clone()
                    } else {
                        Map::new()
                    };
                    let mut touched_thread = false;
                    for (style_file, style, use_comp_props) in &root_styles {
                        if style
                            .variant_combos
                            .iter()
                            .any(|c| c.len() == 1 && c[0] == *name)
                        {
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in
                                eval_style_block_with_props(graph, style_file, style, bindings_ref)
                            {
                                if is_thread_elem && is_thread_prop_key(&k) {
                                    let val = if k == "palette" {
                                        expand_palette_value(expr_to_json_value(&v))
                                    } else {
                                        expr_to_json_value(&v)
                                    };
                                    v_thread.insert(k, val);
                                    touched_thread = true;
                                } else {
                                    let val = if k == "painting" {
                                        resolve_painting_expr(&v)
                                    } else if k == "palette" || k == "tint" {
                                        expand_palette_value(expr_to_json_value(&v))
                                    } else {
                                        expr_to_json_value(&v)
                                    };
                                    let out_k = if k == "tint" { "palette".to_string() } else { k };
                                    form_obj.insert(out_k, val);
                                }
                            }
                        }
                    }
                    if is_thread_elem && (touched_thread || !v_thread.is_empty()) {
                        form_obj.insert("thread".to_string(), Value::Object(v_thread));
                    }
                }
            }
        }

        // Child sub-parts inside an entity (`Flow`, `Arrow`, `Bone`/`Swing` + nested `Joint`)
        // Supports per-variant overrides cleanly via Paperclip's own `style variant <v> { ... }`!
        let mut base_flows = Vec::new();
        let mut base_arrows = Vec::new();
        let mut base_swings = Vec::new();
        let mut var_flows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut var_arrows: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut var_swings: BTreeMap<String, Vec<Value>> = BTreeMap::new();

        for ch in &render.children {
            if let ChildNode::Element(ch_el) = ch {
                let ch_ov = overrides_by_el_id.get(&ch_el.id);
                // `Flow`, `Arrow`/`Path` and `Bone`/`Swing` timings lower to seconds like transitions.
                let is_timed_part =
                    matches!(ch_el.tag.as_str(), "Flow" | "Arrow" | "Path" | "Bone" | "Swing");
                let part_json = |k: &str, v: &Expr| {
                    if is_timed_part {
                        timed_prop_json(k, v)
                    } else {
                        expr_to_json_value(v)
                    }
                };
                let mut arg_obj = Map::new();
                if is_legacy_kind {
                    if let Some(ref el_name) = ch_el.name {
                        arg_obj.insert("id".to_string(), Value::String(el_name.clone()));
                    }
                }
                for (k, v) in &ch_el.args {
                    arg_obj.insert(
                        k.clone(),
                        part_json(k, &eval_expr_with_props(graph, file, v, &prop_bindings)),
                    );
                }
                if let Some(cov) = ch_ov {
                    for (k, v) in &cov.attrs {
                        arg_obj.insert(
                            k.clone(),
                            part_json(k, &eval_expr_with_props(graph, caller_file, v, &empty_props)),
                        );
                    }
                }

                // Collect nested `Joint` children on `Bone`/`Swing`
                let mut joints = Vec::new();
                if matches!(ch_el.tag.as_str(), "Bone" | "Swing") {
                    for jnode in &ch_el.children {
                        if let ChildNode::Element(j_el) = jnode {
                            if j_el.tag == "Joint" {
                                let j_ov = overrides_by_el_id.get(&j_el.id);
                                let mut jobj = Map::new();
                                for (jk, jv) in &j_el.args {
                                    jobj.insert(
                                        jk.clone(),
                                        expr_to_json_value(&eval_expr_with_props(
                                            graph,
                                            file,
                                            jv,
                                            &prop_bindings,
                                        )),
                                    );
                                }
                                if let Some(jov) = j_ov {
                                    for (jk, jv) in &jov.attrs {
                                        jobj.insert(
                                            jk.clone(),
                                            expr_to_json_value(&eval_expr_with_props(
                                                graph,
                                                caller_file,
                                                jv,
                                                &empty_props,
                                            )),
                                        );
                                    }
                                }
                                for js in &j_el.styles {
                                    for (jk, jv) in
                                        eval_style_block_with_props(graph, file, js, &prop_bindings)
                                    {
                                        jobj.insert(jk, expr_to_json_value(&jv));
                                    }
                                }
                                if let Some(jov) = j_ov {
                                    for js in &jov.styles {
                                        for (jk, jv) in eval_style_block_with_props(
                                            graph,
                                            caller_file,
                                            js,
                                            &empty_props,
                                        ) {
                                            jobj.insert(jk, expr_to_json_value(&jv));
                                        }
                                    }
                                }
                                joints.push(Value::Object(jobj));
                            }
                        }
                    }
                    if !joints.is_empty() {
                        arg_obj.insert("joints".to_string(), Value::Array(joints));
                    }
                    arg_obj.remove("id");
                }

                let mut ch_styles: Vec<(&str, &StyleBlock, bool)> =
                    ch_el.styles.iter().map(|s| (file, s, true)).collect();
                if let Some(cov) = ch_ov {
                    for s in &cov.styles {
                        ch_styles.push((caller_file, s, false));
                    }
                }

                let has_base_style = ch_styles.iter().any(|(_, s, _)| s.variant_combos.is_empty());
                let variant_styles: Vec<(&str, &StyleBlock, bool)> = ch_styles
                    .iter()
                    .copied()
                    .filter(|(_, s, _)| !s.variant_combos.is_empty())
                    .collect();

                let mut base_obj = arg_obj.clone();
                for (sf, s, use_comp_props) in &ch_styles {
                    if s.variant_combos.is_empty() {
                        let bindings_ref =
                            if *use_comp_props { &prop_bindings } else { &empty_props };
                        for (k, v) in eval_style_block_with_props(graph, sf, s, bindings_ref) {
                            let val = part_json(&k, &v);
                            base_obj.insert(k, val);
                        }
                    }
                }

                let include_in_base = variant_styles.is_empty() || has_base_style;
                match ch_el.tag.as_str() {
                    "Flow" => {
                        if include_in_base {
                            base_flows.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_flows
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    "Arrow" | "Path" => {
                        if include_in_base {
                            base_arrows.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_arrows
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    "Bone" | "Swing" => {
                        if include_in_base {
                            base_swings.push(Value::Object(base_obj.clone()));
                        }
                        for (sf, vs, use_comp_props) in &variant_styles {
                            let mut vobj = base_obj.clone();
                            let bindings_ref =
                                if *use_comp_props { &prop_bindings } else { &empty_props };
                            for (k, v) in eval_style_block_with_props(graph, sf, vs, bindings_ref) {
                                let val = part_json(&k, &v);
                                vobj.insert(k, val);
                            }
                            for combo in &vs.variant_combos {
                                if combo.len() == 1 {
                                    var_swings
                                        .entry(combo[0].clone())
                                        .or_default()
                                        .push(Value::Object(vobj.clone()));
                                }
                            }
                        }
                    }
                    other => {
                        ent.unknown
                            .insert(other.to_lowercase(), Value::Object(base_obj));
                    }
                }
            }
        }

        if is_legacy_kind {
            if !base_flows.is_empty() {
                ent.unknown
                    .insert("flows".to_string(), Value::Array(base_flows));
            }
            if !base_arrows.is_empty() {
                ent.unknown
                    .insert("arrows".to_string(), Value::Array(base_arrows));
            }
            if !base_swings.is_empty() {
                ent.unknown
                    .insert("swing".to_string(), Value::Array(base_swings));
            }
            let mut forms_map = Map::new();
            for vname in variant_order {
                if let Some(mut fm) = variant_forms.remove(&vname) {
                    if let Some(fl) = var_flows.remove(&vname) {
                        fm.insert("flows".to_string(), Value::Array(fl));
                    }
                    if let Some(ar) = var_arrows.remove(&vname) {
                        fm.insert("arrows".to_string(), Value::Array(ar));
                    }
                    if let Some(sw) = var_swings.remove(&vname) {
                        fm.insert("swing".to_string(), Value::Array(sw));
                    }
                    if !fm.is_empty() {
                        forms_map.insert(vname, Value::Object(fm));
                    }
                }
            }
            if !forms_map.is_empty() {
                ent.unknown
                    .insert("forms".to_string(), Value::Object(forms_map));
            }
        } else {
            if !base_flows.is_empty() {
                base_form.insert("flows".to_string(), Value::Array(base_flows));
            }
            if !base_arrows.is_empty() {
                base_form.insert("arrows".to_string(), Value::Array(base_arrows));
            }
            if !base_swings.is_empty() {
                base_form.insert("swing".to_string(), Value::Array(base_swings));
            }
            let mut forms_map = Map::new();
            if !base_form.is_empty() {
                forms_map.insert("main".to_string(), Value::Object(base_form.clone()));
            }
            for vname in variant_order {
                if let Some(mut fm) = variant_forms.remove(&vname) {
                    if let Some(fl) = var_flows.remove(&vname) {
                        fm.insert("flows".to_string(), Value::Array(fl));
                    }
                    if let Some(ar) = var_arrows.remove(&vname) {
                        fm.insert("arrows".to_string(), Value::Array(ar));
                    }
                    if let Some(sw) = var_swings.remove(&vname) {
                        fm.insert("swing".to_string(), Value::Array(sw));
                    }
                    // Inherit `base_form` geometry & defaults into partial or newly-created variants so
                    // adding a variant (`+ Variant`) or overriding only paint/density/palette never drops
                    // `painting`/`body`/`thread`/`flows`/`arrows`/`swing` and breaks `said.js`.
                    let mut merged = base_form.clone();
                    let fm_has_painting = fm.contains_key("painting");
                    let fm_has_body = fm.contains_key("body");
                    let fm_has_thread = fm.contains_key("thread");
                    if fm_has_painting && !fm_has_body {
                        merged.remove("body");
                    }
                    if fm_has_body && !fm_has_painting {
                        merged.remove("painting");
                    }
                    if fm_has_thread && !fm_has_painting && !fm_has_body {
                        merged.remove("painting");
                        merged.remove("body");
                    }
                    for (k, v) in fm {
                        merged.insert(k, v);
                    }
                    if !merged.is_empty() {
                        forms_map.insert(vname, Value::Object(merged));
                    }
                }
            }
            if !forms_map.is_empty() {
                ent.unknown
                    .insert("forms".to_string(), Value::Object(forms_map));
            }
        }
    }

    // Component-level `transition` declarations -> `NodeTransitionConfig`
    for tr in &comp.transitions {
        // `transition * -> enter extends theme.motion.starlight { delay: 200ms }`: the preset's
        // props (resolved in the preset's own file) come first, then local overrides win.
        let base = tr.extends.as_ref().and_then(|p| graph.resolve_transition(file, p));
        let mut decls: Vec<(&str, &Decl)> = Vec::new();
        if let Some((base_file, base_tr)) = &base {
            decls.extend(base_tr.props.iter().map(|d| (base_file.as_str(), d)));
        }
        decls.extend(tr.props.iter().map(|d| (file, d)));
        if tr.from == "*" && tr.to == "enter" || tr.to == "present" {
            if let Some(ov) = parse_phase_from_decls(graph, &decls) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .enter = Some(ov);
            }
        } else if tr.to == "exit" || tr.to == "absent" {
            if let Some(ov) = parse_phase_from_decls(graph, &decls) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .exit = Some(ov);
            }
        } else {
            let mut values = Map::new();
            let mut kind = "River".to_string();
            for &(file, d) in &decls {
                let resolved = graph.resolve_expr(file, &d.value);
                if d.name == "family" || d.name == "kind" {
                    if let Some(s) = resolved.as_str_like() {
                        kind = s.to_string();
                    }
                } else {
                    values.insert(d.name.clone(), timed_prop_json(&d.name, &resolved));
                }
            }
            ent.transition
                .get_or_insert_with(NodeTransitionConfig::default)
                .change = Some(ChangeTransition {
                kind,
                values,
                unknown: Map::new(),
            });
        }
    }

    if !transition_props.is_empty() {
        let cfg = build_node_transition_config(&transition_props);
        let slot = ent
            .transition
            .get_or_insert_with(NodeTransitionConfig::default);
        if cfg.enter.is_some() {
            slot.enter = cfg.enter;
        }
        if cfg.exit.is_some() {
            slot.exit = cfg.exit;
        }
        if cfg.change.is_some() {
            slot.change = cfg.change;
        }
    }

    ent
}

/// Convert `asset("sources/boat.png", layer: "subject")`, `asset("paintings/starry.sky.json")`,
/// or `"src.subject"` into the canonical painting key used inside `book.paintings`.
fn resolve_painting_expr(expr: &Expr) -> Value {
    if let Expr::FunctionCall { name, args } = expr {
        if name == "asset" {
            let src_path = args
                .first()
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("artwork");
            if let Some(rest) = src_path.strip_prefix("paintings/") {
                let key = rest.strip_suffix(".json").unwrap_or(rest);
                return Value::String(key.to_string());
            }
            let stem = std::path::Path::new(src_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("artwork");
            let layer = args
                .iter()
                .find(|a| a.name.as_deref() == Some("layer"))
                .and_then(|a| a.value.as_str_like());
            let key = match layer {
                Some(l) if !l.is_empty() => format!("src.{stem}.{l}"),
                _ => format!("src.{stem}"),
            };
            return Value::String(key);
        }
    }
    expr_to_json_value(expr)
}

fn transition_canonical_key(tr: &NamedTransitionDecl) -> String {
    tr.doc
        .as_ref()
        .and_then(|d| d.string_annotation("id"))
        .unwrap_or_else(|| tr.name.clone())
}

fn lower_named_transition(graph: &PcGraph, file: &str, tr: &NamedTransitionDecl) -> Value {
    let mut map = Map::new();
    for d in &tr.props {
        let resolved = graph.resolve_expr(file, &d.value);
        map.insert(d.name.clone(), timed_prop_json(&d.name, &resolved));
    }
    Value::Object(map)
}

/// A transition, part (`Flow`, `Arrow`, `Bone`/`Swing`), `Effect` or `Scene` prop as JSON. Only
/// the timing fields `duration` and `delay` change: their measurements lower to numeric seconds
/// (`400ms` -> 0.4, `3.8s` -> 3.8) exactly as phase overrides do. Plain numbers and every other
/// prop stay as written.
fn timed_prop_json(name: &str, value: &Expr) -> Value {
    match (name, value) {
        ("duration" | "delay", Expr::Measurement { .. }) => {
            expr_to_seconds(value).map_or_else(|| expr_to_json_value(value), Value::from)
        }
        _ => expr_to_json_value(value),
    }
}

/// A hold's `enter:` / `exit:` / `change:` arg: a named preset reference (through any import
/// alias) lowers like the preset itself; inline `{ duration: 400ms }` timings become seconds.
fn hold_transition_json(graph: &PcGraph, file: &str, raw: &Expr, resolved: &Expr) -> Value {
    if let Expr::Reference(path) = raw {
        if let Some((tr_file, tr)) = graph.resolve_transition(file, path) {
            return lower_named_transition(graph, &tr_file, tr);
        }
    }
    if let Expr::Map(entries) = resolved {
        let mut map = Map::new();
        for (k, v) in entries {
            map.insert(k.clone(), timed_prop_json(k, v));
        }
        return Value::Object(map);
    }
    expr_to_json_value(resolved)
}

fn resolve_transition_arg(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
) -> Option<(String, Option<Value>)> {
    match expr {
        Expr::Reference(path) => {
            if let Some((tr_file, tr)) = graph.resolve_transition(file, path) {
                Some((
                    transition_canonical_key(tr),
                    Some(lower_named_transition(graph, &tr_file, tr)),
                ))
            } else {
                path.segments.last().map(|s| (s.clone(), None))
            }
        }
        Expr::Keyword(word) => {
            let single = RefPath::single(word.as_str());
            if let Some((tr_file, tr)) = graph.resolve_transition(file, &single) {
                Some((
                    transition_canonical_key(tr),
                    Some(lower_named_transition(graph, &tr_file, tr)),
                ))
            } else {
                Some((word.clone(), None))
            }
        }
        Expr::Str(s) => Some((s.clone(), None)),
        _ => None,
    }
}

/// Lower ordered `(file, decl)` pairs (inherited preset props first, local overrides last) into a
/// phase override; each value resolves in the file that declared it.
fn parse_phase_from_decls(
    graph: &PcGraph,
    decls: &[(&str, &Decl)],
) -> Option<PhaseTransitionOverride> {
    let mut kind = PhaseTransitionKind::Inherit;
    let mut wind_mode = None;
    let mut duration = None;
    let mut delay = None;
    for &(file, d) in decls {
        let val = graph.resolve_expr(file, &d.value);
        match d.name.as_str() {
            "kind" | "motion" => {
                if let Some(s) = val.as_str_like() {
                    kind = PhaseTransitionKind::from(s);
                } else if let Expr::FunctionCall { name, args } = &val {
                    kind = PhaseTransitionKind::from(name.as_str());
                    for a in args {
                        match a.name.as_deref() {
                            Some("mode") | Some("field") => {
                                wind_mode = a.value.as_str_like().map(WindMode::from);
                            }
                            Some("duration") => duration = expr_to_seconds(&a.value),
                            Some("delay") => delay = expr_to_seconds(&a.value),
                            _ => {}
                        }
                    }
                }
            }
            "windMode" | "wind_mode" | "mode" => {
                wind_mode = val.as_str_like().map(WindMode::from);
            }
            "duration" => duration = expr_to_seconds(&val),
            "delay" => delay = expr_to_seconds(&val),
            _ => {}
        }
    }
    Some(PhaseTransitionOverride {
        kind,
        wind_mode,
        duration,
        delay,
        unknown: Map::new(),
    })
}

fn build_node_transition_config(props: &[(String, Value)]) -> NodeTransitionConfig {
    let mut cfg = NodeTransitionConfig::default();
    for (k, v) in props {
        match k.as_str() {
            "enter" => cfg.enter = value_to_phase_override(v),
            "exit" => cfg.exit = value_to_phase_override(v),
            "change" => {
                if let Value::Object(map) = v {
                    let kind = map
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("River")
                        .to_string();
                    let mut values = Map::new();
                    for (mk, mv) in map {
                        if mk != "kind" {
                            values.insert(mk.clone(), mv.clone());
                        }
                    }
                    cfg.change = Some(ChangeTransition {
                        kind,
                        values,
                        unknown: Map::new(),
                    });
                } else if let Some(s) = v.as_str() {
                    cfg.change = Some(ChangeTransition {
                        kind: s.to_string(),
                        values: Map::new(),
                        unknown: Map::new(),
                    });
                }
            }
            _ => {}
        }
    }
    cfg
}

fn value_to_phase_override(v: &Value) -> Option<PhaseTransitionOverride> {
    match v {
        Value::String(s) => Some(PhaseTransitionOverride::new(PhaseTransitionKind::from(
            s.as_str(),
        ))),
        Value::Object(map) => {
            let kind = map
                .get("kind")
                .and_then(Value::as_str)
                .map(PhaseTransitionKind::from)
                .unwrap_or(PhaseTransitionKind::Fade);
            let wind_mode = map
                .get("windMode")
                .or_else(|| map.get("mode"))
                .or_else(|| map.get("field"))
                .and_then(Value::as_str)
                .map(WindMode::from);
            let duration = map.get("duration").and_then(Value::as_f64);
            let delay = map.get("delay").and_then(Value::as_f64);
            Some(PhaseTransitionOverride {
                kind,
                wind_mode,
                duration,
                delay,
                unknown: Map::new(),
            })
        }
        _ => None,
    }
}

fn lower_backplate(graph: &PcGraph, file: &str, el: &ElementNode) -> BookBackplate {
    let mut bp = BookBackplate {
        id: el.name.clone().unwrap_or_else(|| "backplate".to_string()),
        label: None,
        role: None,
        image_url: None,
        color: None,
        width: None,
        height: None,
        depth: 0.2,
        size: 1.0,
        parallax: None,
        parallax_duration: None,
        drift: None,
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

fn merge_hold(dst: &mut BookHold, src: BookHold) {
    if src.at.is_some() {
        dst.at = src.at;
    }
    if src.size.is_some() {
        dst.size = src.size;
    }
    if src.on.is_some() {
        dst.on = src.on;
    }
    if src.palette.is_some() {
        dst.palette = src.palette;
    }
    if src.transition.is_some() {
        dst.transition = src.transition;
    }
    if let Some(src_children) = src.children {
        let mut merged: Vec<(String, BookHold)> = dst
            .children
            .take()
            .map(|kl| kl.0)
            .unwrap_or_default();
        for (cid, ch) in src_children.0 {
            if let Some((_, existing)) = merged.iter_mut().find(|(id, _)| id == &cid) {
                merge_hold(existing, ch);
            } else {
                merged.push((cid, ch));
            }
        }
        dst.children = Some(KeyedList(merged));
    }
    for (k, v) in src.unknown {
        dst.unknown.insert(k, v);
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

// ============================================================================
// Canonical Reverse Emitter: `BookDocument` -> Idiomatic Paperclip `.pc` AST
// ============================================================================

const RESERVED_PC_WORDS: &[&str] = &[
    "style", "variant", "component", "render", "prop", "token", "import", "public", "export",
    "target", "namespace", "transition", "trigger", "slot", "text", "true", "false", "as",
    "extends", "var", "blend", "insert", "override", "script", "default", "on",
];

fn is_valid_pc_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !RESERVED_PC_WORDS.contains(&s)
}

fn sanitize_ident(raw: &str, pascal: bool) -> String {
    let parts: Vec<String> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        return if pascal { "Item".into() } else { "item".into() };
    }
    let mut out = if pascal {
        parts
            .iter()
            .map(|p| {
                let mut ch = p.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), ch.as_str()),
                    None => String::new(),
                }
            })
            .collect::<String>()
    } else {
        let mut s = parts[0].to_ascii_lowercase();
        for p in &parts[1..] {
            let mut ch = p.chars();
            if let Some(c) = ch.next() {
                s.push(c.to_ascii_uppercase());
                s.push_str(ch.as_str());
            }
        }
        s
    };
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out = format!("{}{out}", if pascal { "V" } else { "v" });
    }
    if RESERVED_PC_WORDS.contains(&out.as_str()) {
        out.push_str("Item");
    }
    out
}

fn painting_value_to_pc_expr(val: &Value) -> Expr {
    if let Some(key) = val.as_str() {
        return Expr::FunctionCall {
            name: "asset".to_string(),
            args: vec![CallArg {
                name: None,
                value: Expr::Str(format!("paintings/{key}.json")),
            }],
        };
    }
    crate::skin::json_value_to_expr(val)
}

fn push_behavior_children(
    children: &mut Vec<ChildNode>,
    tag: &str,
    items: &[Value],
    variant_name: Option<&str>,
    seq: &mut usize,
) {
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        *seq += 1;
        let mut args: Vec<(String, Expr)> = Vec::new();
        let mut style_decls: Vec<Decl> = Vec::new();
        let mut joint_children: Vec<ChildNode> = Vec::new();

        for (k, v) in obj {
            if tag == "Bone" && k == "joints" {
                if let Some(jarr) = v.as_array() {
                    for jitem in jarr {
                        if let Some(jobj) = jitem.as_object() {
                            *seq += 1;
                            let jargs = jobj
                                .iter()
                                .map(|(jk, jv)| (jk.clone(), crate::skin::json_value_to_expr(jv)))
                                .collect();
                            joint_children.push(ChildNode::Element(ElementNode {
                                id: format!("joint-{seq}"),
                                namespace: None,
                                tag: "Joint".to_string(),
                                name: None,
                                extends: None,
                                args: jargs,
                                styles: Vec::new(),
                                overrides: Vec::new(),
                                children: Vec::new(),
                                doc: None,
                                span: Span::default(),
                            }));
                        }
                    }
                }
                continue;
            }
            let expr = crate::skin::json_value_to_expr(v);
            if variant_name.is_some() {
                style_decls.push(Decl {
                    id: format!("bd-{seq}-{}", style_decls.len()),
                    name: k.clone(),
                    value: expr,
                    span: Span::default(),
                });
            } else {
                args.push((k.clone(), expr));
            }
        }

        let styles = if let Some(vname) = variant_name {
            vec![StyleBlock {
                id: format!("bst-{seq}"),
                is_public: false,
                name: None,
                variant_combos: vec![vec![vname.to_string()]],
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: style_decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            }]
        } else {
            Vec::new()
        };

        children.push(ChildNode::Element(ElementNode {
            id: format!("beh-{seq}"),
            namespace: None,
            tag: tag.to_string(),
            name: None,
            extends: None,
            args,
            styles,
            overrides: Vec::new(),
            children: joint_children,
            doc: None,
            span: Span::default(),
        }));
    }
}

fn value_as_list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(arr) => arr.clone(),
        Value::Object(_) => vec![v.clone()],
        _ => Vec::new(),
    }
}

/// Extract a pure `target any` `theme.pc` [`Document`] containing palette color tokens from a [`BookDocument`].
pub fn book_theme_to_pc(book: &BookDocument) -> Document {
    let mut colors: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    let mut push_hex = |s: &str| {
        let trimmed = s.trim();
        let b = trimmed.as_bytes();
        if b.len() >= 7
            && b[0] == b'#'
            && b[1..7].iter().all(|c| c.is_ascii_hexdigit())
        {
            let hx = trimmed[..7].to_ascii_lowercase();
            if seen.insert(hx.clone()) {
                colors.push(hx);
            }
        }
    };

    if let Some(ref pal) = book.palette {
        for v in pal.values() {
            if let Some(s) = v.as_str() {
                push_hex(s);
            }
        }
    }
    if let Some(paintings) = book.unknown.get("paintings").and_then(Value::as_object) {
        for pv in paintings.values() {
            if let Some(arr) = pv.get("palette").and_then(Value::as_array) {
                for c in arr {
                    if let Some(s) = c.as_str() {
                        push_hex(s);
                    }
                }
            }
        }
    }
    for (_, ent) in &book.entities.0 {
        if let Some(forms) = ent.unknown.get("forms").and_then(Value::as_object) {
            for fv in forms.values() {
                if let Some(p) = fv.get("painting").and_then(Value::as_object) {
                    for k in ["colours", "palette"] {
                        if let Some(arr) = p.get(k).and_then(Value::as_array) {
                            for c in arr {
                                if let Some(s) = c.as_str() {
                                    push_hex(s);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if colors.is_empty() {
        colors = vec![
            "#f6f1e6".into(),
            "#1d2230".into(),
            "#c85a3a".into(),
            "#4e7a9e".into(),
            "#e8c47a".into(),
        ];
    }

    let names = [
        "ink", "deep", "accent", "warm", "far", "paper", "highlight", "mid", "shadow", "mist",
    ];
    let tokens: Vec<TokenDecl> = colors
        .into_iter()
        .take(10)
        .enumerate()
        .map(|(i, hx)| TokenDecl {
            id: format!("tok-{i}"),
            is_public: true,
            name: names
                .get(i)
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| format!("swatch{}", i + 1)),
            type_expr: None,
            value: Expr::HexColor(hx),
            doc: None,
            span: Span::default(),
        })
        .collect();

    Document {
        id: "theme-doc".to_string(),
        target: Some("any".to_string()),
        imports: Vec::new(),
        namespaces: vec![NamespaceDecl {
            id: "ns-palette".to_string(),
            is_public: true,
            name: "palette".to_string(),
            types: Vec::new(),
            tokens,
            fonts: Vec::new(),
            variants: Vec::new(),
            token_variants: Vec::new(),
            styles: Vec::new(),
            triggers: Vec::new(),
            transitions: Vec::new(),
            namespaces: Vec::new(),
            span: Span::default(),
        }],
        types: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        variants: Vec::new(),
        token_variants: Vec::new(),
        styles: Vec::new(),
        triggers: Vec::new(),
        transitions: Vec::new(),
        components: Vec::new(),
        frames: Vec::new(),
        lint_allows: Vec::new(),
    }
}

/// Convert any canonical [`BookDocument`] into a lossless, idiomatic `target dotwork/brushwork`
/// Paperclip [`Document`] with:
/// - Named `transition` presets inside `namespace motion { ... }` referenced by typed symbol (`motion.wind`)
/// - Clean single-form entities (no dummy `variant is`) and Paperclip `variant` poses for multi-form entities
/// - First-class `Flow`, `Arrow`, and `Bone`/`Joint` child elements (varying via `style variant <v>`)
/// - Typed `asset("paintings/<key>.json")` references for baked point clouds
pub fn book_to_pc(book: &BookDocument) -> Document {
    let mut seq = 0usize;
    let title = book
        .unknown
        .get("title")
        .and_then(Value::as_str)
        .or(book.name.as_deref())
        .unwrap_or("Brushwork Book");

    // 1. Named transition presets (`book.unknown["changes"]`) -> `public namespace motion { transition ... }`
    let mut change_ident_by_key: BTreeMap<String, String> = BTreeMap::new();
    let mut motion_transitions: Vec<NamedTransitionDecl> = Vec::new();
    if let Some(changes) = book.unknown.get("changes").and_then(Value::as_object) {
        for (ck, cv) in changes {
            let ident = if is_valid_pc_ident(ck) {
                ck.clone()
            } else {
                sanitize_ident(ck, false)
            };
            change_ident_by_key.insert(ck.clone(), ident.clone());
            let mut props = Vec::new();
            if let Some(cobj) = cv.as_object() {
                for (pk, pv) in cobj {
                    seq += 1;
                    props.push(Decl {
                        id: format!("tp-{seq}"),
                        name: pk.clone(),
                        value: crate::skin::json_value_to_expr(pv),
                        span: Span::default(),
                    });
                }
            }
            seq += 1;
            let tr_doc = (ident != *ck).then(|| DocComment {
                text: String::new(),
                annotations: vec![DocAnnotation {
                    name: "id".to_string(),
                    args: vec![CallArg {
                        name: None,
                        value: Expr::Str(ck.clone()),
                    }],
                }],
            });
            motion_transitions.push(NamedTransitionDecl {
                id: format!("tr-{seq}"),
                is_public: true,
                name: ident,
                props,
                doc: tr_doc,
                span: Span::default(),
            });
        }
    }

    let namespaces = if motion_transitions.is_empty() {
        Vec::new()
    } else {
        vec![NamespaceDecl {
            id: "ns-motion".to_string(),
            is_public: true,
            name: "motion".to_string(),
            types: Vec::new(),
            tokens: Vec::new(),
            fonts: Vec::new(),
            variants: Vec::new(),
            token_variants: Vec::new(),
            styles: Vec::new(),
            triggers: Vec::new(),
            transitions: motion_transitions,
            namespaces: Vec::new(),
            span: Span::default(),
        }]
    };

    // 2. Cast entities (`book.entities`) -> `public component <CompName>`
    struct EntityMeta {
        comp_name: String,
        base_form_key: Option<String>,
        variant_by_form_key: BTreeMap<String, String>,
    }
    let mut entity_meta: BTreeMap<String, EntityMeta> = BTreeMap::new();
    let mut used_comp_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut components: Vec<ComponentDecl> = Vec::new();

    for (ent_id, ent) in &book.entities.0 {
        let base_label = ent
            .unknown
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(ent_id.as_str());
        let base_pascal = sanitize_ident(base_label, true);
        let mut comp_name = base_pascal.clone();
        let mut suffix = 2usize;
        while used_comp_names.contains(&comp_name) {
            comp_name = format!("{base_pascal}{suffix}");
            suffix += 1;
        }
        used_comp_names.insert(comp_name.clone());

        let mut render_args: Vec<(String, Expr)> = Vec::new();
        if let Some(lbl) = ent.unknown.get("label").and_then(Value::as_str) {
            render_args.push(("label".to_string(), Expr::Str(lbl.to_string())));
        }
        if let Some(dots_val) = ent.unknown.get("dots") {
            render_args.push(("dots".to_string(), crate::skin::json_value_to_expr(dots_val)));
        }

        let mut base_style_decls: Vec<Decl> = Vec::new();
        let mut variant_decls: Vec<VariantDecl> = Vec::new();
        let mut style_blocks: Vec<StyleBlock> = Vec::new();
        let mut entity_children: Vec<ChildNode> = Vec::new();

        // Extract forms cleanly, choosing the cleanest form (no form-level entity-key override) as base pose
        let mut forms_entries: Vec<(String, Map<String, Value>)> = ent
            .unknown
            .get("forms")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(fk, fv)| fv.as_object().map(|o| (fk.clone(), o.clone())))
                    .collect()
            })
            .unwrap_or_default();
        if forms_entries.len() > 1 {
            if let Some(best_idx) = forms_entries
                .iter()
                .position(|(k, _)| matches!(k.as_str(), "is" | "main" | "default" | "idle" | "base"))
                .or_else(|| {
                    forms_entries
                        .iter()
                        .position(|(_, o)| !o.contains_key("density") && !o.contains_key("brush"))
                })
            {
                if best_idx > 0 {
                    let base = forms_entries.remove(best_idx);
                    forms_entries.insert(0, base);
                }
            }
        }

        let base_form_key = forms_entries.first().map(|(k, _)| k.clone());
        let mut variant_by_form_key: BTreeMap<String, String> = BTreeMap::new();
        let mut used_variants: std::collections::BTreeSet<String> =
            std::collections::BTreeSet::new();

        let is_thread_entity = forms_entries
            .first()
            .and_then(|(_, f)| f.get("thread"))
            .is_some_and(Value::is_object);
        let base_thread_map: Map<String, Value> = if is_thread_entity {
            forms_entries
                .first()
                .and_then(|(_, f)| f.get("thread"))
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            Map::new()
        };

        // Entity-level properties (e.g. `density`, `brush`, `paint`, `arc`, `varies`, `loose`)
        for (ek, ev) in &ent.unknown {
            if matches!(ek.as_str(), "label" | "dots" | "forms") {
                continue;
            }
            let adjusted = if ek == "paint" {
                if let Some(pobj) = ev.as_object() {
                    let mut cloned = pobj.clone();
                    if let Some(pas) = cloned.get("as").and_then(Value::as_str) {
                        if base_form_key.as_deref() == Some(pas) {
                            cloned.insert("as".to_string(), Value::String("main".to_string()));
                        }
                    }
                    Value::Object(cloned)
                } else {
                    ev.clone()
                }
            } else {
                ev.clone()
            };
            seq += 1;
            base_style_decls.push(Decl {
                id: format!("ed-{seq}"),
                name: ek.clone(),
                value: crate::skin::json_value_to_expr(&adjusted),
                span: Span::default(),
            });
        }

        // First form -> base `style { ... }` + base `Flow` / `Arrow` / `Bone` children (zero dummy `variant is`!)
        if let Some((_, first_form)) = forms_entries.first() {
            for (fk, fv) in first_form {
                match fk.as_str() {
                    "flows" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Flow",
                            &value_as_list(fv),
                            None,
                            &mut seq,
                        );
                    }
                    "arrows" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Arrow",
                            &value_as_list(fv),
                            None,
                            &mut seq,
                        );
                    }
                    "swing" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Bone",
                            &value_as_list(fv),
                            None,
                            &mut seq,
                        );
                    }
                    "thread" if is_thread_entity => {
                        if let Some(tobj) = fv.as_object() {
                            for (tk, tv) in tobj {
                                seq += 1;
                                base_style_decls.push(Decl {
                                    id: format!("td-{seq}"),
                                    name: tk.clone(),
                                    value: crate::skin::json_value_to_expr(tv),
                                    span: Span::default(),
                                });
                            }
                        }
                    }
                    "painting" => {
                        seq += 1;
                        base_style_decls.push(Decl {
                            id: format!("fd-{seq}"),
                            name: fk.clone(),
                            value: painting_value_to_pc_expr(fv),
                            span: Span::default(),
                        });
                    }
                    _ => {
                        seq += 1;
                        base_style_decls.push(Decl {
                            id: format!("fd-{seq}"),
                            name: fk.clone(),
                            value: crate::skin::json_value_to_expr(fv),
                            span: Span::default(),
                        });
                    }
                }
            }
        }

        // Typed entity `change` override -> base style `change: { kind: River, ... }`; typed
        // `enter` / `exit` overrides -> real `transition * -> enter|exit { ... }` declarations.
        let mut entity_transitions: Vec<TransitionDecl> = Vec::new();
        if let Some(cfg) = ent.transition.as_ref() {
            if let Some(ch) = cfg.change.as_ref() {
                seq += 1;
                base_style_decls.push(Decl {
                    id: format!("ech-{seq}"),
                    name: "change".to_string(),
                    value: change_transition_to_expr(ch),
                    span: Span::default(),
                });
            }
            for (phase, ov) in [("enter", cfg.enter.as_ref()), ("exit", cfg.exit.as_ref())] {
                if let Some(ov) = ov {
                    seq += 1;
                    let tr_id = format!("etr-{seq}");
                    entity_transitions.push(TransitionDecl {
                        id: tr_id,
                        from: "*".to_string(),
                        to: phase.to_string(),
                        bidirectional: false,
                        on_trigger: None,
                        extends: None,
                        props: phase_override_to_decls(ov, &mut seq),
                        stops: Vec::new(),
                        span: Span::default(),
                    });
                }
            }
        }

        if !base_style_decls.is_empty() {
            seq += 1;
            style_blocks.push(StyleBlock {
                id: format!("es-{seq}"),
                is_public: false,
                name: None,
                variant_combos: Vec::new(),
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: base_style_decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            });
        }

        // Additional forms -> real Paperclip `variant <vname>` + `style variant <vname> { ... }`
        for (fk, fobj) in forms_entries.iter().skip(1) {
            let base_v = if is_valid_pc_ident(fk) {
                fk.clone()
            } else {
                sanitize_ident(fk, false)
            };
            let mut vname = base_v.clone();
            let mut vsuf = 2usize;
            while used_variants.contains(&vname) {
                vname = format!("{base_v}{vsuf}");
                vsuf += 1;
            }
            used_variants.insert(vname.clone());
            variant_by_form_key.insert(fk.clone(), vname.clone());

            seq += 1;
            variant_decls.push(VariantDecl {
                id: format!("var-{seq}"),
                kind: VariantKind::Boolean {
                    name: vname.clone(),
                    triggers: Vec::new(),
                },
                span: Span::default(),
            });

            let mut v_decls: Vec<Decl> = Vec::new();
            for (k, v) in fobj {
                match k.as_str() {
                    "flows" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Flow",
                            &value_as_list(v),
                            Some(&vname),
                            &mut seq,
                        );
                    }
                    "arrows" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Arrow",
                            &value_as_list(v),
                            Some(&vname),
                            &mut seq,
                        );
                    }
                    "swing" => {
                        push_behavior_children(
                            &mut entity_children,
                            "Bone",
                            &value_as_list(v),
                            Some(&vname),
                            &mut seq,
                        );
                    }
                    "thread" if is_thread_entity => {
                        if let Some(tobj) = v.as_object() {
                            for (tk, tv) in tobj {
                                if base_thread_map.get(tk) != Some(tv) {
                                    seq += 1;
                                    v_decls.push(Decl {
                                        id: format!("vtd-{seq}"),
                                        name: tk.clone(),
                                        value: crate::skin::json_value_to_expr(tv),
                                        span: Span::default(),
                                    });
                                }
                            }
                        }
                    }
                    "painting" => {
                        seq += 1;
                        v_decls.push(Decl {
                            id: format!("vd-{seq}"),
                            name: k.clone(),
                            value: painting_value_to_pc_expr(v),
                            span: Span::default(),
                        });
                    }
                    _ => {
                        seq += 1;
                        v_decls.push(Decl {
                            id: format!("vd-{seq}"),
                            name: k.clone(),
                            value: crate::skin::json_value_to_expr(v),
                            span: Span::default(),
                        });
                    }
                }
            }

            if !v_decls.is_empty() {
                seq += 1;
                style_blocks.push(StyleBlock {
                    id: format!("vs-{seq}"),
                    is_public: false,
                    name: None,
                    variant_combos: vec![vec![vname.clone()]],
                    pseudo: None,
                    global_target: None,
                    extends: Vec::new(),
                    declarations: v_decls,
                    nested_styles: Vec::new(),
                    span: Span::default(),
                });
            }
        }

        // Preserve canonical entity ID via `@id("<ent_id>")` so `of:` sharing & cast keys round-trip 1-to-1
        let doc = Some(DocComment {
            text: String::new(),
            annotations: vec![DocAnnotation {
                name: "id".to_string(),
                args: vec![CallArg {
                    name: None,
                    value: Expr::Str(ent_id.clone()),
                }],
            }],
        });

        seq += 1;
        components.push(ComponentDecl {
            id: format!("comp-{seq}"),
            is_public: true,
            name: comp_name.clone(),
            implements: None,
            doc,
            scripts: Vec::new(),
            props: Vec::new(),
            namespaces: Vec::new(),
            variants: variant_decls,
            transitions: entity_transitions,
            blends: Vec::new(),
            render: Some(ElementNode {
                id: format!("ent-{seq}"),
                namespace: None,
                tag: if is_thread_entity { "Thread" } else { "Entity" }.to_string(),
                name: None,
                extends: None,
                args: render_args,
                styles: style_blocks,
                overrides: Vec::new(),
                children: entity_children,
                doc: None,
                span: Span::default(),
            }),
            span: Span::default(),
        });

        entity_meta.insert(
            ent_id.clone(),
            EntityMeta {
                comp_name,
                base_form_key,
                variant_by_form_key,
            },
        );
    }

    // Optional book-level `cast` map (`hold_id -> entity_id` OR `{ of: entity_id, runs: ..., ... }`),
    // folded cleanly into component instantiation + default hold args!
    let cast_map: BTreeMap<String, (String, Map<String, Value>)> = book
        .unknown
        .get("cast")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| {
                    if let Some(s) = v.as_str() {
                        Some((k.clone(), (s.to_string(), Map::new())))
                    } else if let Some(obj) = v.as_object() {
                        let of = obj.get("of").and_then(Value::as_str)?.to_string();
                        let mut defaults = Map::new();
                        for (dk, dv) in obj {
                            if dk != "of" {
                                defaults.insert(dk.clone(), dv.clone());
                            }
                        }
                        Some((k.clone(), (of, defaults)))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    // Helper to convert a hold (+ recursive nested children) into a Paperclip component instance
    fn build_hold_element(
        hold_id: &str,
        hold: &BookHold,
        entity_meta: &BTreeMap<String, EntityMeta>,
        cast_map: &BTreeMap<String, (String, Map<String, Value>)>,
        seq: &mut usize,
    ) -> ElementNode {
        let cast_entry = cast_map.get(hold_id);
        let target_ent = hold
            .unknown
            .get("of")
            .and_then(Value::as_str)
            .or_else(|| cast_entry.map(|(of, _)| of.as_str()))
            .unwrap_or(hold_id);
        let meta = entity_meta.get(target_ent);
        let tag = meta
            .map(|m| m.comp_name.clone())
            .unwrap_or_else(|| sanitize_ident(target_ent, true));

        let mut args: Vec<(String, Expr)> = Vec::new();
        let el_name = if is_valid_pc_ident(hold_id) {
            Some(hold_id.to_string())
        } else {
            args.push(("id".to_string(), Expr::Str(hold_id.to_string())));
            None
        };

        // Variant pose activation via typed boolean variant flag (NOT stringly-typed `as:`)
        if let Some(as_form) = hold.unknown.get("as").and_then(Value::as_str) {
            if let Some(m) = meta {
                if m.base_form_key.as_deref() != Some(as_form) {
                    if let Some(vname) = m.variant_by_form_key.get(as_form) {
                        args.push((vname.clone(), Expr::Bool(true)));
                    } else {
                        args.push(("as".to_string(), Expr::Str(as_form.to_string())));
                    }
                }
            } else {
                args.push(("as".to_string(), Expr::Str(as_form.to_string())));
            }
        }

        if let Some([x, y]) = hold.at {
            args.push((
                "at".to_string(),
                Expr::List(vec![Expr::Number(x), Expr::Number(y)]),
            ));
        }
        if let Some(sz) = hold.size {
            args.push(("size".to_string(), Expr::Number(sz)));
        }
        if let Some(ref on) = hold.on {
            args.push(("on".to_string(), Expr::Str(on.clone())));
        }
        if let Some(ref pal) = hold.palette {
            args.push(("palette".to_string(), crate::skin::json_value_to_expr(pal)));
        }
        // Scene-local Enter / Exit / Change overrides -> hold `enter:` / `exit:` / `change:` args
        if let Some(cfg) = hold.transition.as_ref() {
            if let Some(ov) = cfg.enter.as_ref() {
                args.push(("enter".to_string(), phase_override_to_expr(ov)));
            }
            if let Some(ov) = cfg.exit.as_ref() {
                args.push(("exit".to_string(), phase_override_to_expr(ov)));
            }
            if let Some(ch) = cfg.change.as_ref() {
                args.push(("change".to_string(), change_transition_to_expr(ch)));
            }
        }
        let mut child_nodes: Vec<ChildNode> = Vec::new();
        // Merge any book-level `cast` defaults underneath the hold's explicit fields
        let mut merged_unknown = cast_entry
            .map(|(_, defs)| defs.clone())
            .unwrap_or_default();
        for (hk, hv) in &hold.unknown {
            merged_unknown.insert(hk.clone(), hv.clone());
        }
        for (hk, hv) in &merged_unknown {
            if matches!(hk.as_str(), "of" | "as") {
                continue;
            }
            if hk == "effects" {
                for eff in value_as_list(hv) {
                    if let Some(eobj) = eff.as_object() {
                        *seq += 1;
                        let eargs = eobj
                            .iter()
                            .map(|(ek, ev)| (ek.clone(), crate::skin::json_value_to_expr(ev)))
                            .collect();
                        child_nodes.push(ChildNode::Element(ElementNode {
                            id: format!("eff-{seq}"),
                            namespace: None,
                            tag: "Effect".to_string(),
                            name: None,
                            extends: None,
                            args: eargs,
                            styles: Vec::new(),
                            overrides: Vec::new(),
                            children: Vec::new(),
                            doc: None,
                            span: Span::default(),
                        }));
                    }
                }
                continue;
            }
            if hk == "follows" {
                if let Some(arr) = hv.as_array() {
                    let items: Vec<Expr> = arr
                        .iter()
                        .map(|item| {
                            if let Some(s) = item.as_str() {
                                if is_valid_pc_ident(s) {
                                    Expr::Keyword(s.to_string())
                                } else {
                                    Expr::Str(s.to_string())
                                }
                            } else if let Some(obj) = item.as_object() {
                                let entries = obj
                                    .iter()
                                    .map(|(ok, ov)| {
                                        let val = if ok == "of" {
                                            if let Some(s) = ov.as_str().filter(|s| is_valid_pc_ident(s)) {
                                                Expr::Keyword(s.to_string())
                                            } else {
                                                crate::skin::json_value_to_expr(ov)
                                            }
                                        } else {
                                            crate::skin::json_value_to_expr(ov)
                                        };
                                        (ok.clone(), val)
                                    })
                                    .collect();
                                Expr::Map(entries)
                            } else {
                                crate::skin::json_value_to_expr(item)
                            }
                        })
                        .collect();
                    args.push(("follows".to_string(), Expr::List(items)));
                    continue;
                }
            }
            args.push((hk.clone(), crate::skin::json_value_to_expr(hv)));
        }

        if let Some(ref children) = hold.children {
            for (cid, chold) in &children.0 {
                child_nodes.push(ChildNode::Element(build_hold_element(
                    cid,
                    chold,
                    entity_meta,
                    cast_map,
                    seq,
                )));
            }
        }

        *seq += 1;
        ElementNode {
            id: format!("hold-{seq}"),
            namespace: None,
            tag,
            name: el_name,
            extends: None,
            args,
            styles: Vec::new(),
            overrides: Vec::new(),
            children: child_nodes,
            doc: None,
            span: Span::default(),
        }
    }

    // 3. Root Book component (`render Book(title: "...", change: motion.<c>)`)
    let mut book_args: Vec<(String, Expr)> =
        vec![("title".to_string(), Expr::Str(title.to_string()))];
    if let Some(default_change) = book.unknown.get("change").and_then(Value::as_str) {
        if let Some(ident) = change_ident_by_key.get(default_change) {
            book_args.push((
                "change".to_string(),
                Expr::Reference(RefPath {
                    segments: vec!["motion".to_string(), ident.clone()],
                }),
            ));
        } else {
            book_args.push(("change".to_string(), Expr::Str(default_change.to_string())));
        }
    }

    let mut book_style_decls: Vec<Decl> = Vec::new();
    for (bk, bv) in &book.unknown {
        if matches!(bk.as_str(), "title" | "changes" | "change" | "paintings" | "cast") {
            continue;
        }
        seq += 1;
        book_style_decls.push(Decl {
            id: format!("bkd-{seq}"),
            name: bk.clone(),
            value: crate::skin::json_value_to_expr(bv),
            span: Span::default(),
        });
    }
    let book_styles = if book_style_decls.is_empty() {
        Vec::new()
    } else {
        seq += 1;
        vec![StyleBlock {
            id: format!("bks-{seq}"),
            is_public: false,
            name: None,
            variant_combos: Vec::new(),
            pseudo: None,
            global_target: None,
            extends: Vec::new(),
            declarations: book_style_decls,
            nested_styles: Vec::new(),
            span: Span::default(),
        }]
    };

    let mut book_children: Vec<ChildNode> = Vec::new();
    if let Some(ref backplates) = book.backplates {
        for bp in backplates {
            book_children.push(ChildNode::Element(backplate_to_element(bp, &mut seq)));
        }
    }

    let mut used_scene_aliases: std::collections::BTreeSet<String> =
        std::collections::BTreeSet::new();
    for (idx, sc) in book.scenes.iter().enumerate() {
        let sc_name = sc
            .name
            .clone()
            .unwrap_or_else(|| format!("Scene {}", idx + 1));
        let base_alias = sanitize_ident(&sc_name, false);
        let mut sc_alias = base_alias.clone();
        let mut snum = 2usize;
        while used_scene_aliases.contains(&sc_alias) || matches!(sc_alias.as_str(), "scene" | "book") {
            sc_alias = format!("{base_alias}{snum}");
            snum += 1;
        }
        used_scene_aliases.insert(sc_alias.clone());

        let mut sc_args: Vec<(String, Expr)> = vec![("name".to_string(), Expr::Str(sc_name))];
        if let Some(sc_ch_val) = sc.unknown.get("change") {
            if let Some(sc_ch) = sc_ch_val.as_str() {
                if let Some(ident) = change_ident_by_key.get(sc_ch) {
                    sc_args.push((
                        "change".to_string(),
                        Expr::Reference(RefPath {
                            segments: vec!["motion".to_string(), ident.clone()],
                        }),
                    ));
                } else {
                    sc_args.push(("change".to_string(), Expr::Str(sc_ch.to_string())));
                }
            } else {
                sc_args.push((
                    "change".to_string(),
                    crate::skin::json_value_to_expr(sc_ch_val),
                ));
            }
        }

        let mut sc_style_decls = Vec::new();
        for (sk, sv) in &sc.unknown {
            if sk == "change" {
                continue;
            }
            seq += 1;
            sc_style_decls.push(Decl {
                id: format!("scd-{seq}"),
                name: sk.clone(),
                value: crate::skin::json_value_to_expr(sv),
                span: Span::default(),
            });
        }
        let sc_styles = if sc_style_decls.is_empty() {
            Vec::new()
        } else {
            seq += 1;
            vec![StyleBlock {
                id: format!("scs-{seq}"),
                is_public: false,
                name: None,
                variant_combos: Vec::new(),
                pseudo: None,
                global_target: None,
                extends: Vec::new(),
                declarations: sc_style_decls,
                nested_styles: Vec::new(),
                span: Span::default(),
            }]
        };

        let mut hold_children: Vec<ChildNode> = Vec::new();
        if let Some(ref holds) = sc.holds {
            for (hid, hval) in &holds.0 {
                hold_children.push(ChildNode::Element(build_hold_element(
                    hid,
                    hval,
                    &entity_meta,
                    &cast_map,
                    &mut seq,
                )));
            }
        }

        seq += 1;
        book_children.push(ChildNode::Element(ElementNode {
            id: format!("scene-{seq}"),
            namespace: None,
            tag: "Scene".to_string(),
            name: Some(sc_alias),
            extends: None,
            args: sc_args,
            styles: sc_styles,
            overrides: Vec::new(),
            children: hold_children,
            doc: None,
            span: Span::default(),
        }));
    }

    let mut book_comp_name = sanitize_ident(title, true);
    if used_comp_names.contains(&book_comp_name) {
        book_comp_name.push_str("Book");
    }

    seq += 1;
    components.push(ComponentDecl {
        id: format!("comp-book-{seq}"),
        is_public: true,
        name: book_comp_name,
        implements: None,
        doc: None,
        scripts: Vec::new(),
        props: Vec::new(),
        namespaces: Vec::new(),
        variants: Vec::new(),
        transitions: Vec::new(),
        blends: Vec::new(),
        render: Some(ElementNode {
            id: format!("book-{seq}"),
            namespace: None,
            tag: "Book".to_string(),
            name: None,
            extends: None,
            args: book_args,
            styles: book_styles,
            overrides: Vec::new(),
            children: book_children,
            doc: None,
            span: Span::default(),
        }),
        span: Span::default(),
    });

    Document {
        id: "brushwork-doc".to_string(),
        target: Some("dotwork/brushwork".to_string()),
        imports: vec![ImportDecl {
            id: "imp-theme".to_string(),
            path: "./theme.pc".to_string(),
            namespace: "theme".to_string(),
            span: Span::default(),
        }],
        namespaces,
        types: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        variants: Vec::new(),
        token_variants: Vec::new(),
        styles: Vec::new(),
        triggers: Vec::new(),
        transitions: Vec::new(),
        components,
        frames: Vec::new(),
        lint_allows: Vec::new(),
    }
}

/// A bare word (`wind`, `starry`, `River`) as a keyword when it is a plain identifier, else a string.
fn pc_word_expr(word: &str) -> Expr {
    if is_valid_pc_ident(word) {
        Expr::Keyword(word.to_string())
    } else {
        Expr::Str(word.to_string())
    }
}

/// Seconds as a `<n>s` measurement (`expr_to_seconds` reads it back as the same number).
fn seconds_expr(secs: f64) -> Expr {
    Expr::Measurement {
        value: secs,
        unit: "s".to_string(),
    }
}

/// The typed fields of a phase override, in the names both lowering paths read
/// (`parse_phase_from_decls` for `transition * -> enter`, `value_to_phase_override` for hold args).
/// `kind` is always written: the two paths default a missing kind differently.
fn phase_override_entries(ov: &PhaseTransitionOverride) -> Vec<(String, Expr)> {
    let mut out = vec![("kind".to_string(), pc_word_expr(ov.kind.as_str()))];
    if let Some(ref mode) = ov.wind_mode {
        out.push(("windMode".to_string(), pc_word_expr(mode.as_str())));
    }
    if let Some(d) = ov.duration {
        out.push(("duration".to_string(), seconds_expr(d)));
    }
    if let Some(d) = ov.delay {
        out.push(("delay".to_string(), seconds_expr(d)));
    }
    out
}

fn phase_override_to_decls(ov: &PhaseTransitionOverride, seq: &mut usize) -> Vec<Decl> {
    phase_override_entries(ov)
        .into_iter()
        .map(|(name, value)| {
            *seq += 1;
            Decl {
                id: format!("etp-{seq}"),
                name,
                value,
                span: Span::default(),
            }
        })
        .collect()
}

fn phase_override_to_expr(ov: &PhaseTransitionOverride) -> Expr {
    Expr::Map(phase_override_entries(ov))
}

/// `{ kind: "River", <values...> }`, the shape `build_node_transition_config` reads for `change`.
/// The family stays a string: PascalCase words read as component references.
fn change_transition_to_expr(ch: &ChangeTransition) -> Expr {
    let mut entries = vec![("kind".to_string(), Expr::Str(ch.kind.clone()))];
    for (k, v) in &ch.values {
        if k != "kind" {
            entries.push((k.clone(), crate::skin::json_value_to_expr(v)));
        }
    }
    Expr::Map(entries)
}

/// A `Backplate` with every field its element schema declares. The id rides as the element name
/// when it is a plain identifier, else as an explicit `id:` arg (`lower_backplate` reads both).
/// Derived/in-memory fields (`width`, `height`, `bbox`, `pixels`) are not part of the syntax.
fn backplate_to_element(bp: &BookBackplate, seq: &mut usize) -> ElementNode {
    let mut args: Vec<(String, Expr)> = Vec::new();
    let name = if is_valid_pc_ident(&bp.id) {
        Some(bp.id.clone())
    } else {
        args.push(("id".to_string(), Expr::Str(bp.id.clone())));
        None
    };
    if let Some(ref lbl) = bp.label {
        args.push(("label".to_string(), Expr::Str(lbl.clone())));
    }
    if let Some(ref role) = bp.role {
        args.push(("role".to_string(), Expr::Str(role.clone())));
    }
    if let Some(ref url) = bp.image_url {
        args.push(("imageUrl".to_string(), Expr::Str(url.clone())));
    }
    if let Some(ref c) = bp.color {
        args.push(("color".to_string(), Expr::HexColor(c.clone())));
    }
    args.push(("depth".to_string(), Expr::Number(bp.depth)));
    args.push(("size".to_string(), Expr::Number(bp.size)));
    let pair = |[a, b]: [f64; 2]| Expr::List(vec![Expr::Number(a), Expr::Number(b)]);
    if let Some(p) = bp.parallax {
        args.push(("parallax".to_string(), pair(p)));
    }
    if let Some(d) = bp.parallax_duration {
        args.push(("parallaxDuration".to_string(), Expr::Number(d)));
    }
    if let Some(d) = bp.drift {
        args.push(("drift".to_string(), pair(d)));
    }
    for key in ["sway", "pulse"] {
        if let Some(v) = bp.unknown.get(key) {
            args.push((key.to_string(), crate::skin::json_value_to_expr(v)));
        }
    }
    if let Some(w) = bp.wrap {
        args.push(("wrap".to_string(), Expr::Bool(w)));
    }
    if let Some(op) = bp.opacity {
        args.push(("opacity".to_string(), Expr::Number(op)));
    }
    if let Some(v) = bp.visible {
        args.push(("visible".to_string(), Expr::Bool(v)));
    }
    *seq += 1;
    ElementNode {
        id: format!("bp-{seq}"),
        namespace: None,
        tag: "Backplate".to_string(),
        name,
        extends: None,
        args,
        styles: Vec::new(),
        overrides: Vec::new(),
        children: Vec::new(),
        doc: None,
        span: Span::default(),
    }
}

#[cfg(test)]
mod variant_inheritance_tests {
    use super::lower_book;
    use paperclip::{MemoryFileLoader, PcGraph};

    #[test]
    fn brushwork_empty_and_partial_variants_inherit_base_form_cleanly() {
        let src = r##"
target dotwork/brushwork

public component TheBoat {
  variant stormy
  variant tintOnly
  variant badge

  render Entity {
    style {
      painting: "boat.png"
      palette: ["#1e3a5f", "#f5e6c8"]
      stroke: "wet"
    }
    style variant tintOnly {
      palette: ["#ff5500", "#ffd166"]
    }
    style variant badge {
      body: { shape: "circle" }
    }
  }
}

public component OceanBook {
  render Book(title: "Ocean") {
    Scene open {
      TheBoat boat(at: [0.5, 0.5], size: 0.3)
    }
  }
}
"##;
        let loader = MemoryFileLoader::default().with_file("main.pc", src);
        let graph = PcGraph::load("main.pc", &loader).expect("parse pc");
        let book = lower_book(&graph, None).expect("compile book");
        let boat = book.entities.get("boat").expect("boat entity");
        let forms = boat
            .unknown
            .get("forms")
            .and_then(|v| v.as_object())
            .expect("forms map");

        // 1. Base form
        let main = forms.get("main").and_then(|v| v.as_object()).expect("main form");
        assert_eq!(main.get("stroke").and_then(|v| v.as_str()), Some("wet"));
        assert!(main.contains_key("painting"));
        assert!(main.contains_key("palette"));

        // 2. Empty newly-added variant (`variant stormy`) inherits full base_form cleanly
        let stormy = forms.get("stormy").and_then(|v| v.as_object()).expect("stormy form emitted");
        assert_eq!(stormy.get("stroke").and_then(|v| v.as_str()), Some("wet"));
        assert_eq!(stormy.get("palette"), main.get("palette"));
        assert!(stormy.contains_key("painting"), "empty variant must inherit painting");

        // 3. Partial variant (`tintOnly`) inherits painting + stroke while overriding palette
        let tint_only = forms.get("tintOnly").and_then(|v| v.as_object()).expect("tintOnly form");
        assert_eq!(tint_only.get("stroke").and_then(|v| v.as_str()), Some("wet"));
        assert_ne!(tint_only.get("palette"), main.get("palette"));
        assert!(tint_only.contains_key("painting"), "partial variant must inherit painting");

        // 4. Geometry-switching variant (`badge`) swaps `painting` -> `body` cleanly without conflict
        let badge = forms.get("badge").and_then(|v| v.as_object()).expect("badge form");
        assert!(badge.contains_key("body"));
        assert!(!badge.contains_key("painting"), "body variant should drop superseded painting");
        assert_eq!(badge.get("stroke").and_then(|v| v.as_str()), Some("wet"));
    }
}
