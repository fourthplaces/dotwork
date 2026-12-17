//! Full transitive N-hop static-analysis graph differ & blast-radius extractor across
//! components, tokens (including namespaces & `token variant` overrides), `style` mixins
//! (including transitive `extends` chains & `nested_styles`), `trigger`s, `transition` presets,
//! and `font` declarations.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ast::*;
use crate::semantic::{normalize_path, PcGraph};

use super::{BlastRadiusEntry, ModifiedSymbol};

/// Structured output of diffing two complete [`PcGraph`]s (`head` vs `candidate`).
#[derive(Debug, Clone, Default)]
pub struct GraphDiffReport {
    pub modified_symbols: Vec<ModifiedSymbol>,
    pub added_components: BTreeSet<(String, String)>,
    pub removed_components: BTreeSet<(String, String)>,
    pub blast_radius: Vec<BlastRadiusEntry>,
}

/// Extracted canonical symbol fingerprints for a single `.pc` document (covering top-level and
/// arbitrarily nested `namespace` blocks, plus `token variant` override blocks).
#[derive(Default)]
struct DocSymbolMap {
    components: BTreeMap<String, String>,
    tokens: BTreeMap<String, String>,
    /// Keyed by `(combo_key, target_path_display)` -> `(RefPath, serialized_value)`
    token_variant_overrides: BTreeMap<(String, String), (RefPath, String)>,
    style_mixins: BTreeMap<String, String>,
    triggers: BTreeMap<String, String>,
    transitions: BTreeMap<String, String>,
    fonts: BTreeMap<String, String>,
}

fn canonical_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn qualify(prefix: &[String], name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{}.{name}", prefix.join("."))
    }
}

/// Strip source `Span`s by comparing semantic payloads (or serializing a single-symbol doc) so
/// whitespace/line-offset shifts on untouched siblings NEVER create false-positive blast radius!
fn strip_style_block_spans(sb: &StyleBlock) -> StyleBlock {
    StyleBlock {
        id: String::new(),
        is_public: sb.is_public,
        name: sb.name.clone(),
        variant_combos: sb.variant_combos.clone(),
        pseudo: sb.pseudo.clone(),
        global_target: sb.global_target.clone(),
        extends: sb.extends.clone(),
        declarations: sb
            .declarations
            .iter()
            .map(|d| Decl {
                id: String::new(),
                name: d.name.clone(),
                value: d.value.clone(),
                span: Span::default(),
            })
            .collect(),
        nested_styles: sb
            .nested_styles
            .iter()
            .map(strip_style_block_spans)
            .collect(),
        span: Span::default(),
    }
}

fn collect_namespace_symbols(
    prefix: &mut Vec<String>,
    tokens: &[TokenDecl],
    token_variants: &[TokenVariantBlock],
    styles: &[StyleBlock],
    triggers: &[TriggerDecl],
    transitions: &[NamedTransitionDecl],
    fonts: &[FontDecl],
    namespaces: &[NamespaceDecl],
    out: &mut DocSymbolMap,
) {
    for tok in tokens {
        let q = qualify(prefix, &tok.name);
        out.tokens.insert(q, canonical_json(&tok.value));
    }
    for tv in token_variants {
        let combo_key = tv
            .variant_combos
            .iter()
            .map(|c| {
                c.iter()
                    .map(RefPath::display)
                    .collect::<Vec<_>>()
                    .join("+")
            })
            .collect::<Vec<_>>()
            .join(",");
        for ov in &tv.overrides {
            let target_key = qualify(prefix, &ov.target.display());
            out.token_variant_overrides.insert(
                (combo_key.clone(), target_key),
                (ov.target.clone(), canonical_json(&ov.value)),
            );
        }
    }
    for sb in styles {
        if let Some(ref name) = sb.name {
            let q = qualify(prefix, name);
            out.style_mixins
                .insert(q, canonical_json(&strip_style_block_spans(sb)));
        }
    }
    for tr in triggers {
        let q = qualify(prefix, &tr.name);
        out.triggers.insert(q, canonical_json(&tr.combos));
    }
    for nt in transitions {
        let q = qualify(prefix, &nt.name);
        let props: Vec<(&str, &Expr)> = nt
            .props
            .iter()
            .map(|d| (d.name.as_str(), &d.value))
            .collect();
        out.transitions.insert(q, canonical_json(&props));
    }
    for f in fonts {
        let props: Vec<(&str, &Expr)> = f
            .props
            .iter()
            .map(|d| (d.name.as_str(), &d.value))
            .collect();
        // Key by font family name (case-preserved) so fontFamily lookups match cleanly.
        out.fonts.insert(f.family_name(), canonical_json(&props));
    }
    for ns in namespaces {
        prefix.push(ns.name.clone());
        collect_namespace_symbols(
            prefix,
            &ns.tokens,
            &ns.token_variants,
            &ns.styles,
            &ns.triggers,
            &ns.transitions,
            &ns.fonts,
            &ns.namespaces,
            out,
        );
        prefix.pop();
    }
}

fn extract_doc_symbols(doc: &Document) -> DocSymbolMap {
    let mut out = DocSymbolMap::default();
    for comp in &doc.components {
        let mut single = doc.clone();
        single.components = vec![comp.clone()];
        single.frames.clear();
        single.tokens.clear();
        single.token_variants.clear();
        single.styles.clear();
        single.triggers.clear();
        single.transitions.clear();
        single.fonts.clear();
        single.namespaces.clear();
        out.components.insert(
            comp.name.clone(),
            crate::serialize::serialize_document(&single),
        );
    }
    let mut prefix = Vec::new();
    collect_namespace_symbols(
        &mut prefix,
        &doc.tokens,
        &doc.token_variants,
        &doc.styles,
        &doc.triggers,
        &doc.transitions,
        &doc.fonts,
        &doc.namespaces,
        &mut out,
    );
    out
}

fn resolve_token_override_seed(
    graph: &PcGraph,
    file: &str,
    target: &RefPath,
) -> (String, String) {
    if let Some((tf, tok)) = graph.resolve_token(file, target) {
        return (normalize_path(&tf), tok.name.clone());
    }
    let leaf = target
        .segments
        .last()
        .cloned()
        .unwrap_or_else(|| target.display());
    (normalize_path(file), leaf)
}

/// Diff two complete [`PcGraph`]s (`head` vs `candidate`), extracting EVERY changed symbol
/// (components, tokens, namespaces, `token variant` overrides, `style` mixins, `trigger`s,
/// `transition` presets, and `font`s) and computing the merged transitive blast radius across
/// BOTH `head` AND `cand` so removed AND newly added components/callers are all captured!
pub fn diff_graphs(head: &PcGraph, cand: &PcGraph) -> GraphDiffReport {
    let mut all_files: BTreeSet<String> = BTreeSet::new();
    for f in head.documents.keys() {
        all_files.insert(normalize_path(f));
    }
    for f in cand.documents.keys() {
        all_files.insert(normalize_path(f));
    }

    let mut modified: BTreeSet<ModifiedSymbol> = BTreeSet::new();
    let mut added_components: BTreeSet<(String, String)> = BTreeSet::new();
    let mut removed_components: BTreeSet<(String, String)> = BTreeSet::new();

    for file in &all_files {
        let h_syms = head
            .documents
            .get(file)
            .map(|d| extract_doc_symbols(d))
            .unwrap_or_default();
        let c_syms = cand
            .documents
            .get(file)
            .map(|d| extract_doc_symbols(d))
            .unwrap_or_default();

        // 1. Components (modified, added, removed)
        for (name, h_ser) in &h_syms.components {
            match c_syms.components.get(name) {
                Some(c_ser) if c_ser != h_ser => {
                    modified.insert(ModifiedSymbol::Component(file.clone(), name.clone()));
                }
                None => {
                    removed_components.insert((file.clone(), name.clone()));
                    modified.insert(ModifiedSymbol::Component(file.clone(), name.clone()));
                }
                _ => {}
            }
        }
        for name in c_syms.components.keys() {
            if !h_syms.components.contains_key(name) {
                added_components.insert((file.clone(), name.clone()));
                modified.insert(ModifiedSymbol::Component(file.clone(), name.clone()));
            }
        }

        // 2. Tokens (top-level & nested namespaces)
        for (qname, hv) in &h_syms.tokens {
            if c_syms.tokens.get(qname) != Some(hv) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Token(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Token(file.clone(), qname.clone()));
            }
        }
        for qname in c_syms.tokens.keys() {
            if !h_syms.tokens.contains_key(qname) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Token(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Token(file.clone(), qname.clone()));
            }
        }

        // 3. `token variant` overrides (dark/light/theme token overrides!)
        for (k, (target, hv)) in &h_syms.token_variant_overrides {
            if c_syms.token_variant_overrides.get(k).map(|(_, v)| v) != Some(hv) {
                let (tf, tname) = resolve_token_override_seed(head, file, target);
                modified.insert(ModifiedSymbol::Token(tf, tname));
            }
        }
        for (k, (target, _)) in &c_syms.token_variant_overrides {
            if !h_syms.token_variant_overrides.contains_key(k) {
                let (tf, tname) = resolve_token_override_seed(cand, file, target);
                modified.insert(ModifiedSymbol::Token(tf, tname));
            }
        }

        // 4. Named `style` mixins (top-level & nested namespaces)
        for (qname, hv) in &h_syms.style_mixins {
            if c_syms.style_mixins.get(qname) != Some(hv) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::StyleMixin(file.clone(), leaf));
                modified.insert(ModifiedSymbol::StyleMixin(file.clone(), qname.clone()));
            }
        }
        for qname in c_syms.style_mixins.keys() {
            if !h_syms.style_mixins.contains_key(qname) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::StyleMixin(file.clone(), leaf));
                modified.insert(ModifiedSymbol::StyleMixin(file.clone(), qname.clone()));
            }
        }

        // 5. Named `trigger`s
        for (qname, hv) in &h_syms.triggers {
            if c_syms.triggers.get(qname) != Some(hv) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Trigger(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Trigger(file.clone(), qname.clone()));
            }
        }
        for qname in c_syms.triggers.keys() {
            if !h_syms.triggers.contains_key(qname) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Trigger(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Trigger(file.clone(), qname.clone()));
            }
        }

        // 6. Named `transition` presets
        for (qname, hv) in &h_syms.transitions {
            if c_syms.transitions.get(qname) != Some(hv) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Transition(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Transition(file.clone(), qname.clone()));
            }
        }
        for qname in c_syms.transitions.keys() {
            if !h_syms.transitions.contains_key(qname) {
                let leaf = qname.rsplit('.').next().unwrap_or(qname).to_string();
                modified.insert(ModifiedSymbol::Transition(file.clone(), leaf));
                modified.insert(ModifiedSymbol::Transition(file.clone(), qname.clone()));
            }
        }

        // 7. Fonts
        for (family, hv) in &h_syms.fonts {
            if c_syms.fonts.get(family) != Some(hv) {
                modified.insert(ModifiedSymbol::Font(file.clone(), family.clone()));
            }
        }
        for family in c_syms.fonts.keys() {
            if !h_syms.fonts.contains_key(family) {
                modified.insert(ModifiedSymbol::Font(file.clone(), family.clone()));
            }
        }
    }

    let modified_symbols: Vec<ModifiedSymbol> = modified.into_iter().collect();
    if modified_symbols.is_empty() {
        return GraphDiffReport {
            modified_symbols,
            added_components,
            removed_components,
            blast_radius: Vec::new(),
        };
    }

    // Traverse BOTH `head` AND `cand` graphs and merge entries so both pre-existing callers
    // AND newly added components/callers appear accurately in the blast radius!
    let head_br = analyze_blast_radius(head, &modified_symbols);
    let cand_br = analyze_blast_radius(cand, &modified_symbols);
    let blast_radius = merge_blast_radius_entries(head_br, cand_br);

    GraphDiffReport {
        modified_symbols,
        added_components,
        removed_components,
        blast_radius,
    }
}

fn merge_blast_radius_entries(
    a: Vec<BlastRadiusEntry>,
    b: Vec<BlastRadiusEntry>,
) -> Vec<BlastRadiusEntry> {
    let mut merged: BTreeMap<(String, String), BlastRadiusEntry> = BTreeMap::new();
    for entry in a.into_iter().chain(b.into_iter()) {
        let key = (normalize_path(&entry.file), entry.component_name.clone());
        match merged.get_mut(&key) {
            Some(existing) => {
                if entry.hop_depth < existing.hop_depth {
                    existing.hop_depth = entry.hop_depth;
                }
                for id in entry.affected_instance_ids {
                    if !existing.affected_instance_ids.contains(&id) {
                        existing.affected_instance_ids.push(id);
                    }
                }
                for r in entry.reasons {
                    if !existing.reasons.contains(&r) {
                        existing.reasons.push(r);
                    }
                }
            }
            None => {
                merged.insert(key, entry);
            }
        }
    }
    let mut out: Vec<BlastRadiusEntry> = merged.into_values().collect();
    out.sort_by(|x, y| {
        x.hop_depth
            .cmp(&y.hop_depth)
            .then_with(|| x.file.cmp(&y.file))
            .then_with(|| x.component_name.cmp(&y.component_name))
    });
    out
}

#[derive(Default)]
struct SeedSets {
    tokens: BTreeSet<(String, String)>,
    mixins: BTreeSet<(String, String)>,
    triggers: BTreeSet<(String, String)>,
    transitions: BTreeSet<(String, String)>,
    fonts: BTreeSet<String>, // lowercase font family names
}

impl SeedSets {
    fn has_non_component_seeds(&self) -> bool {
        !self.tokens.is_empty()
            || !self.mixins.is_empty()
            || !self.triggers.is_empty()
            || !self.transitions.is_empty()
            || !self.fonts.is_empty()
    }
}

/// Pure static N-hop reverse-dependency analyzer: given a [`PcGraph`] and modified symbols
/// (components, tokens, style mixins, triggers, transitions, fonts), computes EVERY directly
/// and transitively affected component across the entire workspace with hop depth, exact
/// affected `sourceId`s, and human-readable reasons.
pub fn analyze_blast_radius(
    graph: &PcGraph,
    seed_symbols: &[ModifiedSymbol],
) -> Vec<BlastRadiusEntry> {
    let mut entries: BTreeMap<(String, String), BlastRadiusEntry> = BTreeMap::new();
    let mut queue: VecDeque<(String, String, usize)> = VecDeque::new();
    let mut seeds = SeedSets::default();

    for sym in seed_symbols {
        match sym {
            ModifiedSymbol::Component(file, name) => {
                let norm = normalize_path(file);
                if let Some(doc) = graph.documents.get(&norm) {
                    if let Some(comp) = doc.components.iter().find(|c| c.name == *name) {
                        let key = (norm.clone(), name.clone());
                        let root_id = comp
                            .render
                            .as_ref()
                            .map(|r| vec![r.id.clone()])
                            .unwrap_or_default();
                        entries.entry(key).or_insert_with(|| BlastRadiusEntry {
                            file: norm.clone(),
                            component_name: name.clone(),
                            hop_depth: 0,
                            affected_instance_ids: root_id,
                            reasons: vec![format!("modified component `{name}`")],
                        });
                        queue.push_back((norm, name.clone(), 0));
                    }
                }
            }
            ModifiedSymbol::Token(file, tok_name) => {
                seeds.tokens.insert((normalize_path(file), tok_name.clone()));
            }
            ModifiedSymbol::StyleMixin(file, mixin_name) => {
                seeds
                    .mixins
                    .insert((normalize_path(file), mixin_name.clone()));
            }
            ModifiedSymbol::Trigger(file, trig_name) => {
                seeds
                    .triggers
                    .insert((normalize_path(file), trig_name.clone()));
            }
            ModifiedSymbol::Transition(file, trans_name) => {
                seeds
                    .transitions
                    .insert((normalize_path(file), trans_name.clone()));
            }
            ModifiedSymbol::Font(_file, family) => {
                seeds.fonts.insert(family.trim().to_ascii_lowercase());
            }
        }
    }

    // Seed Hop-1 consumers of any modified token / style mixin / trigger / transition / font!
    if seeds.has_non_component_seeds() {
        for (f_path, doc) in &graph.documents {
            let norm_file = normalize_path(f_path);
            for comp in &doc.components {
                let mut hit_ids: Vec<String> = Vec::new();
                let mut reasons: BTreeSet<String> = BTreeSet::new();

                // Check component-level prop defaults for token refs
                for (_, prop) in comp.all_props() {
                    if let Some(ref default_expr) = prop.default {
                        let mut hit_toks = BTreeSet::new();
                        if expr_uses_any_token(graph, &norm_file, default_expr, &seeds.tokens, &mut hit_toks)
                        {
                            for tok in hit_toks {
                                reasons.insert(format!("prop `{}` uses token `{tok}`", prop.name));
                            }
                            if let Some(ref root) = comp.render {
                                hit_ids.push(root.id.clone());
                            }
                        }
                    }
                }

                // Check component-level variants referencing modified triggers
                if !seeds.triggers.is_empty() {
                    for v in &comp.variants {
                        let combos = match &v.kind {
                            VariantKind::Boolean { triggers, .. }
                            | VariantKind::Exclusive { triggers, .. } => triggers,
                        };
                        for combo in combos {
                            for atom in combo {
                                if let TriggerAtom::Reference(rp) = atom {
                                    if let Some((tf, tr)) = graph.resolve_trigger(&norm_file, rp) {
                                        let norm_tf = normalize_path(&tf);
                                        if seeds.triggers.contains(&(norm_tf, tr.name.clone())) {
                                            reasons.insert(format!("uses trigger `{}`", tr.name));
                                            if let Some(ref root) = comp.render {
                                                hit_ids.push(root.id.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Check component-level transitions referencing modified named transition presets
                if !seeds.transitions.is_empty() {
                    for tr in &comp.transitions {
                        if let Some(ref ext) = tr.extends {
                            if let Some((tf, preset)) = graph.resolve_transition(&norm_file, ext) {
                                let norm_tf = normalize_path(&tf);
                                if seeds.transitions.contains(&(norm_tf, preset.name.clone())) {
                                    reasons
                                        .insert(format!("uses transition `{}`", preset.name));
                                    if let Some(ref root) = comp.render {
                                        hit_ids.push(root.id.clone());
                                    }
                                }
                            }
                        }
                    }
                }

                // Traverse full render tree (Element + Text + Slot + Insert + Overrides + nested_styles + transitive mixins)
                if let Some(ref root) = comp.render {
                    collect_element_symbol_hits(
                        graph,
                        &norm_file,
                        root,
                        &seeds,
                        &mut hit_ids,
                        &mut reasons,
                    );
                }

                if !reasons.is_empty() {
                    let key = (norm_file.clone(), comp.name.clone());
                    let is_new = !entries.contains_key(&key);
                    let entry = entries.entry(key).or_insert_with(|| BlastRadiusEntry {
                        file: norm_file.clone(),
                        component_name: comp.name.clone(),
                        hop_depth: 1,
                        affected_instance_ids: Vec::new(),
                        reasons: Vec::new(),
                    });
                    for id in hit_ids {
                        if !entry.affected_instance_ids.contains(&id) {
                            entry.affected_instance_ids.push(id);
                        }
                    }
                    for r in reasons {
                        if !entry.reasons.contains(&r) {
                            entry.reasons.push(r);
                        }
                    }
                    if is_new {
                        queue.push_back((norm_file.clone(), comp.name.clone(), 1));
                    }
                }
            }
        }
    }

    // BFS transitive reverse component callers (Hop 1 -> Hop 2 -> Hop N!)
    let mut expanded: BTreeSet<(String, String)> = BTreeSet::new();
    while let Some((target_file, target_name, depth)) = queue.pop_front() {
        if !expanded.insert((target_file.clone(), target_name.clone())) {
            continue;
        }
        for (f_path, doc) in &graph.documents {
            let norm_file = normalize_path(f_path);
            for comp in &doc.components {
                if norm_file == target_file && comp.name == target_name {
                    continue;
                }
                let Some(ref root) = comp.render else {
                    continue;
                };
                let mut inst_ids = Vec::new();
                collect_component_instance_ids(
                    graph,
                    &norm_file,
                    root,
                    &target_file,
                    &target_name,
                    &mut inst_ids,
                );
                if !inst_ids.is_empty() {
                    let next_depth = depth + 1;
                    let key = (norm_file.clone(), comp.name.clone());
                    let is_new = !entries.contains_key(&key);
                    let entry = entries.entry(key).or_insert_with(|| BlastRadiusEntry {
                        file: norm_file.clone(),
                        component_name: comp.name.clone(),
                        hop_depth: next_depth,
                        affected_instance_ids: Vec::new(),
                        reasons: Vec::new(),
                    });
                    if next_depth < entry.hop_depth {
                        entry.hop_depth = next_depth;
                    }
                    for id in inst_ids {
                        if !entry.affected_instance_ids.contains(&id) {
                            entry.affected_instance_ids.push(id);
                        }
                    }
                    let reason = format!("uses component `{target_name}`");
                    if !entry.reasons.contains(&reason) {
                        entry.reasons.push(reason);
                    }
                    if is_new {
                        queue.push_back((norm_file.clone(), comp.name.clone(), next_depth));
                    }
                }
            }
        }
    }

    let mut out: Vec<BlastRadiusEntry> = entries.into_values().collect();
    out.sort_by(|a, b| {
        a.hop_depth
            .cmp(&b.hop_depth)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.component_name.cmp(&b.component_name))
    });
    out
}

fn collect_component_instance_ids_children(
    graph: &PcGraph,
    cur_file: &str,
    children: &[ChildNode],
    target_file: &str,
    target_name: &str,
    out: &mut Vec<String>,
) {
    for ch in children {
        match ch {
            ChildNode::Element(c) => {
                collect_component_instance_ids(graph, cur_file, c, target_file, target_name, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                collect_component_instance_ids_children(
                    graph,
                    cur_file,
                    children,
                    target_file,
                    target_name,
                    out,
                );
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn collect_component_instance_ids(
    graph: &PcGraph,
    cur_file: &str,
    el: &ElementNode,
    target_file: &str,
    target_name: &str,
    out: &mut Vec<String>,
) {
    if let Some((f, c)) = graph.resolve_component(cur_file, el.namespace.as_deref(), &el.tag) {
        if normalize_path(&f) == target_file && c.name == target_name {
            out.push(el.id.clone());
        }
    }
    collect_component_instance_ids_children(
        graph,
        cur_file,
        &el.children,
        target_file,
        target_name,
        out,
    );
}

fn check_style_block_hits(
    graph: &PcGraph,
    cur_file: &str,
    sb: &StyleBlock,
    seeds: &SeedSets,
    reasons: &mut BTreeSet<String>,
    visited_mixins: &mut BTreeSet<(String, String)>,
) -> bool {
    let mut matched = false;
    for d in &sb.declarations {
        if !seeds.tokens.is_empty() {
            let mut hit_toks = BTreeSet::new();
            if expr_uses_any_token(graph, cur_file, &d.value, &seeds.tokens, &mut hit_toks) {
                matched = true;
                for tok in hit_toks {
                    reasons.insert(format!("uses token `{tok}`"));
                }
            }
        }
        if !seeds.fonts.is_empty()
            && matches!(
                d.name.as_str(),
                "fontFamily" | "font-family" | "font"
            )
        {
            if let Some(hit_font) = expr_uses_any_font(&d.value, &seeds.fonts) {
                matched = true;
                reasons.insert(format!("uses font `{hit_font}`"));
            }
        }
    }

    // Follow `extends` mixin chains transitively (arbitrary depth, cycle-guarded!).
    for ext in &sb.extends {
        if let Some((mf_raw, mixin)) = graph.resolve_style_mixin(cur_file, ext) {
            let mf = normalize_path(&mf_raw);
            let mname = mixin.name.clone().unwrap_or_else(|| ext.display());
            if seeds.mixins.contains(&(mf.clone(), mname.clone()))
                || seeds.mixins.contains(&(mf.clone(), ext.display()))
            {
                matched = true;
                reasons.insert(format!("extends style `{mname}`"));
            }
            let visit_key = (mf.clone(), mname);
            if visited_mixins.insert(visit_key) {
                if check_style_block_hits(graph, &mf, mixin, seeds, reasons, visited_mixins) {
                    matched = true;
                }
            }
        }
    }

    // Recurse into nested `style variant ...` / `style "::pseudo"` / `style global "..."` blocks!
    for nested in &sb.nested_styles {
        if check_style_block_hits(graph, cur_file, nested, seeds, reasons, visited_mixins) {
            matched = true;
        }
    }

    matched
}

fn collect_children_symbol_hits(
    graph: &PcGraph,
    cur_file: &str,
    children: &[ChildNode],
    seeds: &SeedSets,
    hit_ids: &mut Vec<String>,
    reasons: &mut BTreeSet<String>,
) {
    for ch in children {
        match ch {
            ChildNode::Element(c) => {
                collect_element_symbol_hits(graph, cur_file, c, seeds, hit_ids, reasons);
            }
            ChildNode::Text {
                id, value, styles, ..
            } => {
                let mut matched = false;
                if !seeds.tokens.is_empty() {
                    let mut hit_toks = BTreeSet::new();
                    if expr_uses_any_token(graph, cur_file, value, &seeds.tokens, &mut hit_toks) {
                        matched = true;
                        for tok in hit_toks {
                            reasons.insert(format!("uses token `{tok}`"));
                        }
                    }
                }
                let mut visited_mixins = BTreeSet::new();
                for sb in styles {
                    if check_style_block_hits(
                        graph,
                        cur_file,
                        sb,
                        seeds,
                        reasons,
                        &mut visited_mixins,
                    ) {
                        matched = true;
                    }
                }
                if matched {
                    hit_ids.push(id.clone());
                }
            }
            ChildNode::Slot {
                id,
                styles,
                children,
                ..
            } => {
                let mut matched = false;
                let mut visited_mixins = BTreeSet::new();
                for sb in styles {
                    if check_style_block_hits(
                        graph,
                        cur_file,
                        sb,
                        seeds,
                        reasons,
                        &mut visited_mixins,
                    ) {
                        matched = true;
                    }
                }
                if matched {
                    hit_ids.push(id.clone());
                }
                collect_children_symbol_hits(graph, cur_file, children, seeds, hit_ids, reasons);
            }
            ChildNode::Insert { children, .. } => {
                collect_children_symbol_hits(graph, cur_file, children, seeds, hit_ids, reasons);
            }
        }
    }
}

fn collect_element_symbol_hits(
    graph: &PcGraph,
    cur_file: &str,
    el: &ElementNode,
    seeds: &SeedSets,
    hit_ids: &mut Vec<String>,
    reasons: &mut BTreeSet<String>,
) {
    let mut matched_here = false;
    if !seeds.tokens.is_empty() {
        for (_, expr) in &el.args {
            let mut hit_toks = BTreeSet::new();
            if expr_uses_any_token(graph, cur_file, expr, &seeds.tokens, &mut hit_toks) {
                matched_here = true;
                for tok in hit_toks {
                    reasons.insert(format!("uses token `{tok}`"));
                }
            }
        }
    }
    let mut visited_mixins = BTreeSet::new();
    for sb in &el.styles {
        if check_style_block_hits(graph, cur_file, sb, seeds, reasons, &mut visited_mixins) {
            matched_here = true;
        }
    }
    // Check `override` blocks attached to component instances!
    for ov in &el.overrides {
        for sb in &ov.styles {
            if check_style_block_hits(graph, cur_file, sb, seeds, reasons, &mut visited_mixins) {
                matched_here = true;
            }
        }
        if !seeds.tokens.is_empty() {
            for (_, expr) in &ov.attrs {
                let mut hit_toks = BTreeSet::new();
                if expr_uses_any_token(graph, cur_file, expr, &seeds.tokens, &mut hit_toks) {
                    matched_here = true;
                    for tok in hit_toks {
                        reasons.insert(format!("uses token `{tok}`"));
                    }
                }
            }
            if let Some(ref txt) = ov.text {
                let mut hit_toks = BTreeSet::new();
                if expr_uses_any_token(graph, cur_file, txt, &seeds.tokens, &mut hit_toks) {
                    matched_here = true;
                    for tok in hit_toks {
                        reasons.insert(format!("uses token `{tok}`"));
                    }
                }
            }
        }
    }
    if matched_here {
        hit_ids.push(el.id.clone());
    }
    collect_children_symbol_hits(graph, cur_file, &el.children, seeds, hit_ids, reasons);
}

fn expr_uses_any_font(expr: &Expr, fonts: &BTreeSet<String>) -> Option<String> {
    match expr {
        Expr::Str(s) | Expr::Keyword(s) | Expr::Raw(s) => {
            let lower = s.to_ascii_lowercase();
            for fam in fonts {
                if lower.contains(fam) {
                    return Some(fam.clone());
                }
            }
            None
        }
        Expr::Reference(rp) | Expr::Var(rp) => {
            let lower = rp.display().to_ascii_lowercase();
            for fam in fonts {
                if lower.contains(fam) {
                    return Some(fam.clone());
                }
            }
            None
        }
        Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => {
            xs.iter().find_map(|x| expr_uses_any_font(x, fonts))
        }
        _ => None,
    }
}

fn expr_uses_any_token(
    graph: &PcGraph,
    cur_file: &str,
    expr: &Expr,
    tokens: &BTreeSet<(String, String)>,
    hit_tokens: &mut BTreeSet<String>,
) -> bool {
    match expr {
        Expr::Var(path) | Expr::Reference(path) => {
            if let Some((tf_raw, tok)) = graph.resolve_token(cur_file, path) {
                let tf = normalize_path(&tf_raw);
                if tokens.contains(&(tf.clone(), tok.name.clone()))
                    || tokens.contains(&(tf, path.display()))
                {
                    hit_tokens.insert(tok.name.clone());
                    return true;
                }
            }
            false
        }
        Expr::FunctionCall { args, .. } => args
            .iter()
            .any(|a| expr_uses_any_token(graph, cur_file, &a.value, tokens, hit_tokens)),
        Expr::List(xs) | Expr::Spaced(xs) | Expr::Comma(xs) => xs
            .iter()
            .any(|x| expr_uses_any_token(graph, cur_file, x, tokens, hit_tokens)),
        Expr::Map(entries) => entries
            .iter()
            .any(|(_, v)| expr_uses_any_token(graph, cur_file, v, tokens, hit_tokens)),
        Expr::Range { min, max } => {
            expr_uses_any_token(graph, cur_file, min, tokens, hit_tokens)
                || expr_uses_any_token(graph, cur_file, max, tokens, hit_tokens)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    fn load_graph(files: &[(&str, &str)], entry: &str) -> PcGraph {
        let mut loader = MemoryFileLoader::default();
        for (p, src) in files {
            loader = loader.with_file(*p, *src);
        }
        let mut g = PcGraph::load(entry, &loader).expect("load entry graph");
        for (p, _) in files {
            let norm = normalize_path(p);
            if !g.documents.contains_key(&norm) {
                if let Ok(sub) = PcGraph::load(p, &loader) {
                    for (k, v) in sub.documents {
                        g.documents.entry(k).or_insert(v);
                    }
                }
            }
        }
        g
    }

    #[test]
    fn diff_graphs_extracts_mixins_token_variants_triggers_transitions_fonts_and_add_remove() {
        let base_tokens = r#"target any
public variant dark
public token surface = #ffffff
public font BrandSans { family: "BrandSans" }
public namespace palette {
  public token accent = #2563eb
}
token variant dark {
  surface: #0f172a
}
"#;
        let base_styles = r#"target html
import "./tokens.pc" as t
public trigger narrow { "@media (max-width: 640px)" }
public transition snappy { duration: 180ms }
public style baseCard {
  background: var(t.surface)
  borderRadius: 12px
}
public style elevatedCard extends baseCard {
  padding: 16px
}
"#;
        let base_ui = r#"target html
import "./tokens.pc" as t
import "./styles.pc" as st
public component Card {
  variant compact trigger { st.narrow }
  transition base -> compact extends st.snappy {}
  render div box {
    style extends st.elevatedCard {
      color: var(t.palette.accent)
      fontFamily: "BrandSans"
    }
    text "Card"
  }
}
public component Untouched {
  render div plain {
    style { padding: 4px }
    text "Static"
  }
}
"#;
        let base_page = r#"target html
import "./ui.pc" as ui
public component Page {
  render div root {
    ui.Card hero()
  }
}
"#;
        let head = load_graph(
            &[
                ("tokens.pc", base_tokens),
                ("styles.pc", base_styles),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );

        // 1. Transitive style mixin edit (`baseCard`) -> seeds Card (Hop 1) + Page (Hop 2), excludes Untouched!
        let cand_mixin = load_graph(
            &[
                ("tokens.pc", base_tokens),
                ("styles.pc", &base_styles.replace("12px", "24px")),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        let diff_mixin = diff_graphs(&head, &cand_mixin);
        let names: Vec<(&str, usize)> = diff_mixin
            .blast_radius
            .iter()
            .map(|e| (e.component_name.as_str(), e.hop_depth))
            .collect();
        assert_eq!(names, vec![("Card", 1), ("Page", 2)]);

        // 2. `token variant dark` override edit -> seeds Card (through 2-hop mixin `baseCard`) + Page!
        let cand_tv = load_graph(
            &[
                ("tokens.pc", &base_tokens.replace("#0f172a", "#020617")),
                ("styles.pc", base_styles),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        let diff_tv = diff_graphs(&head, &cand_tv);
        assert!(diff_tv.blast_radius.iter().any(|e| e.component_name == "Card"));
        assert!(diff_tv.blast_radius.iter().any(|e| e.component_name == "Page"));
        assert!(!diff_tv.blast_radius.iter().any(|e| e.component_name == "Untouched"));

        // 3. Trigger + Transition + Font edits each seed Card + Page (never Untouched)!
        let cand_trig = load_graph(
            &[
                ("tokens.pc", base_tokens),
                ("styles.pc", &base_styles.replace("640px", "720px")),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        assert!(diff_graphs(&head, &cand_trig)
            .blast_radius
            .iter()
            .any(|e| e.component_name == "Card"));

        let cand_trans = load_graph(
            &[
                ("tokens.pc", base_tokens),
                ("styles.pc", &base_styles.replace("180ms", "320ms")),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        assert!(diff_graphs(&head, &cand_trans)
            .blast_radius
            .iter()
            .any(|e| e.component_name == "Card"));

        let cand_font = load_graph(
            &[
                (
                    "tokens.pc",
                    &base_tokens.replace(
                        r#"family: "BrandSans""#,
                        "family: \"BrandSans\"\n  weight: \"400 700\"",
                    ),
                ),
                ("styles.pc", base_styles),
                ("ui.pc", base_ui),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        assert!(diff_graphs(&head, &cand_font)
            .blast_radius
            .iter()
            .any(|e| e.component_name == "Card"));

        // 4. Added & Removed components tracked accurately across `head` U `cand`!
        let ui_add_rm = base_ui.replace(
            "public component Untouched {\n  render div plain {\n    style { padding: 4px }\n    text \"Static\"\n  }\n}",
            "public component FreshModal {\n  render div modal {\n    text \"New\"\n  }\n}",
        );
        let cand_add_rm = load_graph(
            &[
                ("tokens.pc", base_tokens),
                ("styles.pc", base_styles),
                ("ui.pc", &ui_add_rm),
                ("page.pc", base_page),
            ],
            "page.pc",
        );
        let diff_ar = diff_graphs(&head, &cand_add_rm);
        assert!(diff_ar
            .added_components
            .contains(&("ui.pc".to_string(), "FreshModal".to_string())));
        assert!(diff_ar
            .removed_components
            .contains(&("ui.pc".to_string(), "Untouched".to_string())));
        assert!(diff_ar
            .blast_radius
            .iter()
            .any(|e| e.component_name == "FreshModal"));
        assert!(diff_ar
            .blast_radius
            .iter()
            .any(|e| e.component_name == "Untouched"));
    }
}
