//! `target dotwork/brushwork` lowerer: lowers `.pc` Brushwork scenes, 3D spheres/landscapes,
//! particle flows & drawn arrows, multi-form characters (`variant form = ...`), `Scene extends`
//! inheritance, backplates, and `Enter / Change / Exit` transitions into canonical
//! `dotwork_schema::book::BookDocument`.

use std::collections::BTreeMap;

use dotwork_schema::book::{
    BookBackplate, BookDocument, BookEntity, BookHold, BookScene, ChangeTransition,
    NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};
use dotwork_schema::keyed::KeyedList;
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::semantic::PcGraph;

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
    for (k, v) in &render.args {
        if k == "name" {
            let resolved = graph.resolve_expr(&graph.entry, v);
            book_name = resolved.as_str_like().map(str::to_string);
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
    let mut scenes: Vec<BookScene> = Vec::new();
    let mut scenes_by_alias: BTreeMap<String, BookScene> = BTreeMap::new();
    let mut backplates: Vec<BookBackplate> = Vec::new();

    for child in &render.children {
        let ChildNode::Element(el) = child else {
            continue;
        };
        match el.tag.as_str() {
            "Backplate" => {
                backplates.push(lower_backplate(graph, &graph.entry, el));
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

                // Scene name & optional extra args (e.g. `bg`, `ambient`, `wind`)
                for (k, v) in &el.args {
                    let resolved = graph.resolve_expr(&graph.entry, v);
                    if k == "name" {
                        scene.name = resolved.as_str_like().map(str::to_string);
                    } else {
                        scene.unknown.insert(k.clone(), expr_to_json_value(&resolved));
                    }
                }

                // Scene base style declarations (e.g. `wind`, `paper`, `atmosphere`)
                for style in &el.styles {
                    if style.variant_combos.is_empty() {
                        for (k, v) in graph.flatten_style_block(&graph.entry, style) {
                            scene.unknown.insert(k, expr_to_json_value(&v));
                        }
                    }
                }

                // Scene holds (merge into inherited holds if `Scene extends`)
                let mut holds_vec: Vec<(String, BookHold)> = scene
                    .holds
                    .take()
                    .map(|kl| kl.0)
                    .unwrap_or_default();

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
                        let (ent_id, hold) = lower_scene_instance(
                            graph,
                            &graph.entry,
                            inst,
                            &mut entities,
                            &mut entity_index,
                        )?;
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
                scenes.push(scene);
            }
            _ => {}
        }
    }

    let mut unknown = Map::new();
    if !existing_paintings.is_empty() {
        unknown.insert(
            "paintings".to_string(),
            Value::Object(existing_paintings.clone()),
        );
    }

    Ok(BookDocument {
        name: book_name,
        palette: if palette.is_empty() {
            None
        } else {
            Some(palette)
        },
        entities: KeyedList(entities),
        scenes,
        backplates: if backplates.is_empty() {
            None
        } else {
            Some(backplates)
        },
        unknown,
    })
}

fn lower_scene_instance(
    graph: &PcGraph,
    file: &str,
    inst: &ElementNode,
    entities: &mut Vec<(String, BookEntity)>,
    entity_index: &mut BTreeMap<String, usize>,
) -> Result<(String, BookHold), String> {
    // Explicit `id:` arg or `as alias` or lowercased tag
    let ent_id = inst
        .args
        .iter()
        .find(|(k, _)| k == "id")
        .and_then(|(_, v)| graph.resolve_expr(file, v).as_str_like().map(str::to_string))
        .or_else(|| inst.name.clone())
        .unwrap_or_else(|| inst.tag.to_lowercase());

    // Ensure entity is registered in the normalized cast (`book.entities`)
    if !entity_index.contains_key(&ent_id) {
        let entity = if let Some((comp_file, comp)) =
            graph.resolve_component(file, inst.namespace.as_deref(), &inst.tag)
        {
            lower_entity_component(graph, &comp_file, comp)
        } else {
            let mut ent = BookEntity::default();
            ent.unknown
                .insert("kind".to_string(), Value::String(inst.tag.clone()));
            ent
        };
        let idx = entities.len();
        entities.push((ent_id.clone(), entity));
        entity_index.insert(ent_id.clone(), idx);
    }

    // Build `BookHold` from instance args + inline styles + nested children
    let mut hold = BookHold::default();
    let mut transition_props: Vec<(String, Value)> = Vec::new();

    for (k, v) in &inst.args {
        let resolved = graph.resolve_expr(file, v);
        match k.as_str() {
            "id" => {}
            "at" => hold.at = expr_to_pair(&resolved),
            "size" => hold.size = resolved.as_f64(),
            "on" => hold.on = resolved.as_str_like().map(str::to_string),
            "palette" => hold.palette = Some(expr_to_json_value(&resolved)),
            "enter" | "exit" | "change" => {
                transition_props.push((k.clone(), expr_to_json_value(&resolved)));
            }
            other => {
                // Classic Paperclip boolean variant flag (`Her her(standing: true)`) -> sets `form` / `as`
                if matches!(resolved, Expr::Bool(true)) {
                    let is_bool_variant = graph
                        .resolve_component(file, inst.namespace.as_deref(), &inst.tag)
                        .is_some_and(|(_, comp)| {
                            comp.variants.iter().any(|var| {
                                matches!(&var.kind, VariantKind::Boolean { name, .. } if name == other)
                            })
                        });
                    if is_bool_variant {
                        hold.unknown
                            .insert("form".to_string(), Value::String(other.to_string()));
                        hold.unknown
                            .insert("as".to_string(), Value::String(other.to_string()));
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
            for (k, v) in graph.flatten_style_block(file, style) {
                match k.as_str() {
                    "at" => hold.at = expr_to_pair(&v),
                    "size" => hold.size = v.as_f64(),
                    "on" => hold.on = v.as_str_like().map(str::to_string),
                    "palette" => hold.palette = Some(expr_to_json_value(&v)),
                    "enter" | "exit" | "change" => {
                        transition_props.push((k, expr_to_json_value(&v)));
                    }
                    other => {
                        hold.unknown
                            .insert(other.to_string(), expr_to_json_value(&v));
                    }
                }
            }
        }
    }

    if !transition_props.is_empty() {
        hold.transition = Some(build_node_transition_config(&transition_props));
    }

    // Nested held children (e.g. `Her` riding on `Boat` or `Moon` orbiting `Planet`)
    let mut child_holds = Vec::new();
    for ch in &inst.children {
        if let ChildNode::Element(ch_el) = ch {
            let (ch_id, ch_hold) =
                lower_scene_instance(graph, file, ch_el, entities, entity_index)?;
            child_holds.push((ch_id, ch_hold));
        }
    }
    if !child_holds.is_empty() {
        hold.children = Some(KeyedList(child_holds));
    }

    Ok((ent_id, hold))
}

fn lower_entity_component(graph: &PcGraph, file: &str, comp: &ComponentDecl) -> BookEntity {
    let mut ent = BookEntity::default();
    let mut transition_props: Vec<(String, Value)> = Vec::new();

    // Base properties from component props (including namespaced props)
    for (_ns, prop) in comp.all_props() {
        if let Some(ref def) = prop.default {
            let resolved = graph.resolve_expr(file, def);
            ent.unknown
                .insert(prop.name.clone(), expr_to_json_value(&resolved));
        }
    }

    if let Some(ref render) = comp.render {
        // Root element tag (e.g. `Entity`, `Sphere`, `Landscape`, `Doodle`)
        for (k, v) in &render.args {
            let resolved = graph.resolve_expr(file, v);
            if k == "painting" {
                ent.unknown
                    .insert(k.clone(), resolve_painting_expr(&resolved));
            } else {
                ent.unknown.insert(k.clone(), expr_to_json_value(&resolved));
            }
        }

        // Base style -> entity properties (`say`, `flows`, `arrows`, `body`, `solid`, `spin`, `swing`, `painting`, etc.)
        for style in &render.styles {
            if style.variant_combos.is_empty() {
                for (k, v) in graph.flatten_style_block(file, style) {
                    if matches!(k.as_str(), "enter" | "exit" | "change") {
                        transition_props.push((k, expr_to_json_value(&v)));
                    } else if k == "painting" {
                        ent.unknown.insert(k, resolve_painting_expr(&v));
                    } else {
                        ent.unknown.insert(k, expr_to_json_value(&v));
                    }
                }
            }
        }

        // Both classic Paperclip boolean variants (`variant standing`, `variant walking`) AND
        // exclusive variants (`variant form = sitting | standing | walking`) -> `forms: { ... }`
        let mut forms_map = Map::new();
        for variant in &comp.variants {
            match &variant.kind {
                VariantKind::Exclusive {
                    group,
                    states,
                    initial,
                    ..
                } => {
                    if group == "form" {
                        ent.unknown
                            .insert("defaultForm".to_string(), Value::String(initial.clone()));
                    }
                    for st in states {
                        let mut form_obj = Map::new();
                        for style in &render.styles {
                            if style
                                .variant_combos
                                .iter()
                                .any(|c| c.len() == 1 && c[0] == *st)
                            {
                                for (k, v) in graph.flatten_style_block(file, style) {
                                    form_obj.insert(k, expr_to_json_value(&v));
                                }
                            }
                        }
                        if !form_obj.is_empty() {
                            forms_map.insert(st.clone(), Value::Object(form_obj));
                        }
                    }
                }
                VariantKind::Boolean { name, .. } => {
                    let mut form_obj = Map::new();
                    for style in &render.styles {
                        if style
                            .variant_combos
                            .iter()
                            .any(|c| c.len() == 1 && c[0] == *name)
                        {
                            for (k, v) in graph.flatten_style_block(file, style) {
                                form_obj.insert(k, expr_to_json_value(&v));
                            }
                        }
                    }
                    if !form_obj.is_empty() {
                        forms_map.insert(name.clone(), Value::Object(form_obj));
                    }
                }
            }
        }
        if !forms_map.is_empty() {
            ent.unknown
                .insert("forms".to_string(), Value::Object(forms_map));
        }

        // Child sub-parts inside an entity (`Flow`, `Arrow`, `Bone`/`Swing` + nested `Joint`, `Part`, `Solid`)
        let mut flows = Vec::new();
        let mut arrows = Vec::new();
        let mut swings = Vec::new();
        for ch in &render.children {
            if let ChildNode::Element(ch_el) = ch {
                let mut obj = Map::new();
                if let Some(ref el_name) = ch_el.name {
                    obj.insert("id".to_string(), Value::String(el_name.clone()));
                }
                for (k, v) in &ch_el.args {
                    obj.insert(
                        k.clone(),
                        expr_to_json_value(&graph.resolve_expr(file, v)),
                    );
                }
                for s in &ch_el.styles {
                    for (k, v) in graph.flatten_style_block(file, s) {
                        obj.insert(k, expr_to_json_value(&v));
                    }
                }
                match ch_el.tag.as_str() {
                    "Flow" => flows.push(Value::Object(obj)),
                    "Arrow" | "Path" => arrows.push(Value::Object(obj)),
                    "Bone" | "Swing" => {
                        // Collect nested `Joint` children into `joints: [...]` for Brushwork's BONES chain!
                        let mut joints = Vec::new();
                        for jnode in &ch_el.children {
                            if let ChildNode::Element(j_el) = jnode {
                                if j_el.tag == "Joint" {
                                    let mut jobj = Map::new();
                                    for (jk, jv) in &j_el.args {
                                        jobj.insert(
                                            jk.clone(),
                                            expr_to_json_value(&graph.resolve_expr(file, jv)),
                                        );
                                    }
                                    for js in &j_el.styles {
                                        for (jk, jv) in graph.flatten_style_block(file, js) {
                                            jobj.insert(jk, expr_to_json_value(&jv));
                                        }
                                    }
                                    joints.push(Value::Object(jobj));
                                }
                            }
                        }
                        if !joints.is_empty() {
                            obj.insert("joints".to_string(), Value::Array(joints));
                        }
                        // Remove internal `id` on Brushwork swing objects if redundant so `said.js` reads cleanly
                        obj.remove("id");
                        swings.push(Value::Object(obj));
                    }
                    other => {
                        ent.unknown.insert(other.to_lowercase(), Value::Object(obj));
                    }
                }
            }
        }
        if !flows.is_empty() {
            ent.unknown.insert("flows".to_string(), Value::Array(flows));
        }
        if !arrows.is_empty() {
            ent.unknown
                .insert("arrows".to_string(), Value::Array(arrows));
        }
        if !swings.is_empty() {
            ent.unknown
                .insert("swing".to_string(), Value::Array(swings));
        }
    }

    // Component-level `transition` declarations -> `NodeTransitionConfig`
    for tr in &comp.transitions {
        if tr.from == "*" && tr.to == "enter" || tr.to == "present" {
            if let Some(ov) = parse_phase_from_decls(graph, file, &tr.props) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .enter = Some(ov);
            }
        } else if tr.to == "exit" || tr.to == "absent" {
            if let Some(ov) = parse_phase_from_decls(graph, file, &tr.props) {
                ent.transition
                    .get_or_insert_with(NodeTransitionConfig::default)
                    .exit = Some(ov);
            }
        } else {
            let mut values = Map::new();
            let mut kind = "River".to_string();
            for d in &tr.props {
                let resolved = graph.resolve_expr(file, &d.value);
                if d.name == "family" || d.name == "kind" {
                    if let Some(s) = resolved.as_str_like() {
                        kind = s.to_string();
                    }
                } else {
                    values.insert(d.name.clone(), expr_to_json_value(&resolved));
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

/// Convert `asset("sources/boat.png", layer: "subject")` or `"src.subject"` into the
/// canonical painting key (`src.boat.subject` / `src.subject`) used inside `book.paintings`.
fn resolve_painting_expr(expr: &Expr) -> Value {
    if let Expr::FunctionCall { name, args } = expr {
        if name == "asset" {
            let src_path = args
                .first()
                .and_then(|a| a.value.as_str_like())
                .unwrap_or("artwork");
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

fn parse_phase_from_decls(
    graph: &PcGraph,
    file: &str,
    decls: &[Decl],
) -> Option<PhaseTransitionOverride> {
    let mut kind = PhaseTransitionKind::Inherit;
    let mut wind_mode = None;
    let mut duration = None;
    let mut delay = None;
    for d in decls {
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
            "imageUrl" | "image_url" => bp.image_url = resolved.as_str_like().map(str::to_string),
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
