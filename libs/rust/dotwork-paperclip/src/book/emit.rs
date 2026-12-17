//! Canonical reverse emitter: `BookDocument` -> idiomatic Paperclip `.pc` AST.

use std::collections::BTreeMap;

use dotwork_brushwork::book::{
    BookBackplate, BookDocument, BookHold, ChangeTransition, PhaseTransitionOverride,
};
use serde_json::{Map, Value};

use paperclip::ast::*;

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
                                signals: Vec::new(),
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
            signals: Vec::new(),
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

    let mut namespaces = if motion_transitions.is_empty() {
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
            signals: Vec::new(),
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
                signals: Vec::new(),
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
            .of
            .as_deref()
            .or_else(|| hold.unknown.get("of").and_then(Value::as_str))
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
        let as_form_val = hold
            .as_form
            .as_deref()
            .or_else(|| hold.unknown.get("as").and_then(Value::as_str));
        if let Some(as_form) = as_form_val {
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
        if let Some(d) = hold.depth {
            args.push(("depth".to_string(), Expr::Number(d)));
        }
        if let Some(o) = hold.order {
            args.push(("order".to_string(), Expr::Number(o)));
        }
        if let Some(a) = hold.alpha {
            args.push(("alpha".to_string(), Expr::Number(a)));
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
                            signals: Vec::new(),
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
            if hk == "editGroup" {
                continue;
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
            signals: Vec::new(),
            overrides: Vec::new(),
            children: child_nodes,
            doc: None,
            span: Span::default(),
        }
    }

    // 3. Root Book component (`render Book(title: "...", transparent: true, change: motion.<c>)`)
    let mut book_args: Vec<(String, Expr)> =
        vec![("title".to_string(), Expr::Str(title.to_string()))];
    if book.unknown.get("transparent").and_then(Value::as_bool) == Some(true) {
        book_args.push(("transparent".to_string(), Expr::Bool(true)));
    }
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
    if let Some(look_obj) = book.unknown.get("look").and_then(Value::as_object) {
        for (lk, lv) in look_obj {
            seq += 1;
            book_style_decls.push(Decl {
                id: format!("bkd-{seq}"),
                name: lk.clone(),
                value: crate::skin::json_value_to_expr(lv),
                span: Span::default(),
            });
        }
    }
    for (bk, bv) in &book.unknown {
        if matches!(
            bk.as_str(),
            "title"
                | "transparent"
                | "roleDefaults"
                | "tokenBindings"
                | "changes"
                | "change"
                | "paintings"
                | "cast"
                | "look"
        ) {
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
        book_children.extend(build_backplate_elements(backplates, &mut seq));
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
            signals: Vec::new(),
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

    // Reconstruct root `Book` component `prop`s (and local tokens when `tokenBindings` are present)
    // from `roleDefaults` / `tokenBindings` so `BookDocument -> .pc -> BookDocument` preserves theme
    // roles and token bindings losslessly through idiomatic Paperclip v2 props & tokens.
    let mut book_tokens: Vec<TokenDecl> = Vec::new();
    let mut book_props: Vec<PropDecl> = Vec::new();
    let token_bindings_map = book
        .unknown
        .get("tokenBindings")
        .and_then(Value::as_object);
    if let Some(role_defaults_map) = book.unknown.get("roleDefaults").and_then(Value::as_object) {
        let mut used_prop_names = std::collections::BTreeSet::new();
        let mut emitted_tokens = std::collections::BTreeSet::new();
        for (role_name, hex_val) in role_defaults_map {
            let Some(hex_str) = hex_val.as_str() else {
                continue;
            };
            let mut prop_name = sanitize_ident(role_name, false);
            if prop_name.is_empty() || used_prop_names.contains(&prop_name) {
                prop_name = format!("role_{}", sanitize_ident(role_name, false));
            }
            used_prop_names.insert(prop_name.clone());

            let default_expr = if let Some(tok_id) =
                token_bindings_map.and_then(|m| m.get(role_name)).and_then(Value::as_str)
            {
                let is_valid_tok_ident = |s: &str| {
                    !s.is_empty()
                        && s.chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        && s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                };
                if tok_id.contains('.') {
                    let segs: Vec<String> = tok_id
                        .split('.')
                        .filter(|s| !s.is_empty())
                        .map(|s| sanitize_ident(s, false))
                        .collect();
                    if segs.len() >= 2 {
                        let ns_name = segs[0].clone();
                        let tname = segs[1..].join("_");
                        let fq = format!("{ns_name}.{tname}");
                        if emitted_tokens.insert(fq) {
                            seq += 1;
                            let tok = TokenDecl {
                                id: format!("tok-{seq}"),
                                is_public: true,
                                name: tname.clone(),
                                type_expr: None,
                                value: crate::skin::json_value_to_expr(&Value::String(
                                    hex_str.to_string(),
                                )),
                                doc: None,
                                span: Span::default(),
                            };
                            if let Some(existing_ns) =
                                namespaces.iter_mut().find(|n| n.name == ns_name)
                            {
                                existing_ns.tokens.push(tok);
                            } else {
                                seq += 1;
                                namespaces.push(NamespaceDecl {
                                    id: format!("ns-{seq}"),
                                    is_public: true,
                                    name: ns_name.clone(),
                                    types: Vec::new(),
                                    tokens: vec![tok],
                                    fonts: Vec::new(),
                                    variants: Vec::new(),
                                    token_variants: Vec::new(),
                                    styles: Vec::new(),
                                    triggers: Vec::new(),
                                    transitions: Vec::new(),
                                    namespaces: Vec::new(),
                                    span: Span::default(),
                                });
                            }
                        }
                        Expr::Var(RefPath {
                            segments: vec![ns_name, tname],
                        })
                    } else {
                        crate::skin::json_value_to_expr(&Value::String(hex_str.to_string()))
                    }
                } else {
                    let tname = if is_valid_tok_ident(tok_id) {
                        tok_id.to_string()
                    } else {
                        sanitize_ident(tok_id, false)
                    };
                    if !tname.is_empty() {
                        if emitted_tokens.insert(tname.clone()) {
                            seq += 1;
                            book_tokens.push(TokenDecl {
                                id: format!("tok-{seq}"),
                                is_public: true,
                                name: tname.clone(),
                                type_expr: None,
                                value: crate::skin::json_value_to_expr(&Value::String(
                                    hex_str.to_string(),
                                )),
                                doc: None,
                                span: Span::default(),
                            });
                        }
                        Expr::Var(RefPath {
                            segments: vec![tname],
                        })
                    } else {
                        crate::skin::json_value_to_expr(&Value::String(hex_str.to_string()))
                    }
                }
            } else {
                crate::skin::json_value_to_expr(&Value::String(hex_str.to_string()))
            };

            seq += 1;
            let role_decl_id = format!("prole-{seq}");
            seq += 1;
            book_props.push(PropDecl {
                id: format!("prop-{seq}"),
                name: prop_name,
                prop_type: Some("color".to_string()),
                type_expr: None,
                optional: false,
                default: Some(default_expr),
                constraints: vec![Decl {
                    id: role_decl_id,
                    name: "role".to_string(),
                    value: Expr::Str(role_name.clone()),
                    span: Span::default(),
                }],
                doc: None,
                span: Span::default(),
            });
        }
    }

    seq += 1;
    components.push(ComponentDecl {
        id: format!("comp-book-{seq}"),
        is_public: true,
        name: book_comp_name,
        implements: None,
        doc: None,
        scripts: Vec::new(),
        props: book_props,
        signals: Vec::new(),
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
            signals: Vec::new(),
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
        imports: Vec::new(),
        namespaces,
        types: Vec::new(),
        tokens: book_tokens,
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

/// Reconstruct nested `Backplate` AST nodes from flat `book.backplates` using optional `parent` links.
fn build_backplate_elements(backplates: &[BookBackplate], seq: &mut usize) -> Vec<ChildNode> {
    let by_id: BTreeMap<&str, &BookBackplate> =
        backplates.iter().map(|bp| (bp.id.as_str(), bp)).collect();
    let mut children_by_parent: BTreeMap<&str, Vec<&BookBackplate>> = BTreeMap::new();
    let mut roots: Vec<&BookBackplate> = Vec::new();
    for bp in backplates {
        let parent = bp
            .parent
            .as_deref()
            .or_else(|| bp.unknown.get("parent").and_then(Value::as_str))
            .filter(|pid| *pid != bp.id.as_str() && by_id.contains_key(pid));
        if let Some(pid) = parent {
            children_by_parent.entry(pid).or_default().push(bp);
        } else {
            roots.push(bp);
        }
    }
    fn build_node(
        bp: &BookBackplate,
        parent_size: Option<f64>,
        children_by_parent: &BTreeMap<&str, Vec<&BookBackplate>>,
        seq: &mut usize,
    ) -> ElementNode {
        let mut el = backplate_to_element(bp, parent_size, seq);
        if let Some(kids) = children_by_parent.get(bp.id.as_str()) {
            for kid in kids {
                el.children.push(ChildNode::Element(build_node(
                    kid,
                    Some(bp.size),
                    children_by_parent,
                    seq,
                )));
            }
        }
        el
    }
    roots
        .into_iter()
        .map(|bp| ChildNode::Element(build_node(bp, None, &children_by_parent, seq)))
        .collect()
}

/// A `Backplate` with every field its element schema declares. The id rides as the element name
/// when it is a plain identifier, else as an explicit `id:` arg (`lower_backplate` reads both).
/// Derived/in-memory fields (`width`, `height`, `bbox`, `pixels`) are not part of the syntax.
fn backplate_to_element(
    bp: &BookBackplate,
    parent_size: Option<f64>,
    seq: &mut usize,
) -> ElementNode {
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
    if let Some(ref asset) = bp.asset {
        args.push(("asset".to_string(), Expr::Str(asset.clone())));
    }
    // The sampled painting a native plane draws (`painting:`), kept so book -> `.pc` -> book
    // never loses the binding.
    if let Some(painting) = bp.unknown.get("painting").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        args.push(("painting".to_string(), Expr::Str(painting.to_string())));
    }
    if let Some(ref c) = bp.color {
        args.push(("color".to_string(), Expr::HexColor(c.clone())));
    }
    args.push(("depth".to_string(), Expr::Number(bp.depth)));
    if let Some(ps) = parent_size.filter(|s| s.is_finite() && *s > 0.0) {
        let rel = ((bp.size / ps) * 1e6).round() / 1e6;
        if (rel - 1.0).abs() > 1e-6 {
            args.push(("size".to_string(), Expr::Number(rel)));
        }
    } else {
        args.push(("size".to_string(), Expr::Number(bp.size)));
    }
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
    if let Some(ref v) = bp.sway {
        args.push(("sway".to_string(), crate::skin::json_value_to_expr(v)));
    }
    if let Some(ref v) = bp.pulse {
        args.push(("pulse".to_string(), crate::skin::json_value_to_expr(v)));
    }
    for key in ["sway", "pulse"] {
        let already = (key == "sway" && bp.sway.is_some()) || (key == "pulse" && bp.pulse.is_some());
        if !already {
            if let Some(v) = bp.unknown.get(key) {
                args.push((key.to_string(), crate::skin::json_value_to_expr(v)));
            }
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
        signals: Vec::new(),
        overrides: Vec::new(),
        children: Vec::new(),
        doc: None,
        span: Span::default(),
    }
}

