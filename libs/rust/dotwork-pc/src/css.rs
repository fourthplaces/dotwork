//! `target html` lowerer (Benchmark #1): lowers `.pc` documents into explicit zero-cascade
//! scoped DOM + CSS stylesheets, one-way React/TSX codegen, and self-contained HTML previews.
//!
//! Preserves CSS shorthands, `calc(...)`, Grid `[line-name]` tracks, `:hover` / `@media`
//! triggers, `override a.b.c` scoping, physical spring `linear(...)` easings (via
//! `dotwork_core::PhysicalSpring`), and `animation-timeline: scroll()` blends.

use std::collections::BTreeMap;

use dotwork_core::{PhysicalSpring, SpringState};
use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::PcGraph;
use crate::serialize::{format_expr, format_number};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CssRule {
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    pub declarations: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HtmlNode {
    Element {
        source_id: String,
        tag: String,
        class_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attrs: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        children: Vec<HtmlNode>,
    },
    Text {
        source_id: String,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        class_name: Option<String>,
    },
    SlotPlaceholder {
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fallback: Vec<HtmlNode>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoweredComponent {
    pub name: String,
    pub is_public: bool,
    pub props: Vec<PropDecl>,
    pub variants: Vec<VariantDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameBounds>,
    pub root: HtmlNode,
    pub root_class: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlCssOutput {
    pub components: Vec<LoweredComponent>,
    pub frames: Vec<(Option<FrameBounds>, HtmlNode)>,
    pub rules: Vec<CssRule>,
    pub keyframes: Vec<String>,
    pub css: String,
}

pub fn lower_html_css(graph: &PcGraph) -> Result<HtmlCssOutput, String> {
    let doc = graph.entry_doc()?;
    let target = doc.effective_target();
    if target != "html" && target != "any" {
        return Err(format!(
            "cannot lower `.pc` file with `target {target}` through HTML/CSS lowerer"
        ));
    }

    let mut ctx = CssLowerCtx {
        graph,
        rules: Vec::new(),
        keyframes: Vec::new(),
    };

    let mut components = Vec::new();
    for comp in &doc.components {
        let Some(ref render) = comp.render else {
            continue;
        };
        let frame = extract_frame_bounds(comp.doc.as_ref().or(render.doc.as_ref()));
        let root_class = scoped_class(&comp.name, &render.tag, &render.id);
        let root = ctx.lower_element(
            &graph.entry,
            comp,
            render,
            &root_class,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
        );
        ctx.emit_component_transitions(&graph.entry, comp, &root_class);
        ctx.emit_component_blends(&graph.entry, comp, &root_class);
        components.push(LoweredComponent {
            name: comp.name.clone(),
            is_public: comp.is_public,
            props: comp.props.clone(),
            variants: comp.variants.clone(),
            frame,
            root,
            root_class,
        });
    }

    let mut frames = Vec::new();
    let dummy_comp = ComponentDecl {
        id: "frame".to_string(),
        is_public: false,
        name: "Frame".to_string(),
        doc: None,
        props: Vec::new(),
        variants: Vec::new(),
        transitions: Vec::new(),
        blends: Vec::new(),
        render: None,
        span: Span::default(),
    };
    for frame_el in &doc.frames {
        let bounds = extract_frame_bounds(frame_el.doc.as_ref());
        let cls = scoped_class("Frame", &frame_el.tag, &frame_el.id);
        let node = ctx.lower_element(
            &graph.entry,
            &dummy_comp,
            frame_el,
            &cls,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
        );
        frames.push((bounds, node));
    }

    let css = render_css(&ctx.rules, &ctx.keyframes);
    Ok(HtmlCssOutput {
        components,
        frames,
        rules: ctx.rules,
        keyframes: ctx.keyframes,
        css,
    })
}

struct CssLowerCtx<'a> {
    graph: &'a PcGraph,
    rules: Vec<CssRule>,
    keyframes: Vec<String>,
}

impl<'a> CssLowerCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    fn lower_element(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        el: &ElementNode,
        root_class: &str,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, Vec<HtmlNode>>,
        incoming_overrides: &[(Vec<String>, Vec<StyleBlock>)],
    ) -> HtmlNode {
        // Check if `el` instantiates another component in the graph
        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            if let Some(ref target_render) = target_comp.render {
                // Build prop bindings from call args
                let mut child_props = BTreeMap::new();
                for p in &target_comp.props {
                    let resolved = self.graph.resolve_expr(&target_file, &p.default);
                    child_props.insert(p.name.clone(), expr_to_plain_text(&resolved));
                }
                for (k, v) in &el.args {
                    let resolved = self.graph.resolve_expr(file, v);
                    child_props.insert(k.clone(), expr_to_plain_text(&resolved));
                }

                // Collect `insert` blocks + implicit default children for slots
                let mut child_slots: BTreeMap<String, Vec<HtmlNode>> = BTreeMap::new();
                let mut default_children = Vec::new();
                for ch in &el.children {
                    match ch {
                        ChildNode::Insert { name, children, .. } => {
                            let lowered = children
                                .iter()
                                .map(|c| {
                                    self.lower_child(
                                        file,
                                        owner_comp,
                                        c,
                                        root_class,
                                        prop_bindings,
                                        slot_inserts,
                                        &[],
                                    )
                                })
                                .collect();
                            child_slots.insert(name.clone(), lowered);
                        }
                        other => {
                            default_children.push(self.lower_child(
                                file,
                                owner_comp,
                                other,
                                root_class,
                                prop_bindings,
                                slot_inserts,
                                &[],
                            ));
                        }
                    }
                }
                if !default_children.is_empty() && !child_slots.contains_key("children") {
                    child_slots.insert("children".to_string(), default_children);
                }

                // Collect explicit `override` rules from this instance
                let mut child_overrides: Vec<(Vec<String>, Vec<StyleBlock>)> = el
                    .overrides
                    .iter()
                    .map(|ov| (ov.path.clone(), ov.styles.clone()))
                    .collect();
                // Instance-level styles apply to the instantiated component root
                if !el.styles.is_empty() {
                    child_overrides.push((Vec::new(), el.styles.clone()));
                }

                let inst_root_class = format!(
                    "{}__{}",
                    scoped_class(&target_comp.name, &target_render.tag, &target_render.id),
                    sanitize_ident(&el.id)
                );
                let node = self.lower_element(
                    &target_file,
                    target_comp,
                    target_render,
                    &inst_root_class,
                    &child_props,
                    &child_slots,
                    &child_overrides,
                );
                self.emit_component_transitions(&target_file, target_comp, &inst_root_class);
                return node;
            }
        }

        let class_name = if el.id == owner_comp.render.as_ref().map(|r| r.id.as_str()).unwrap_or("")
        {
            root_class.to_string()
        } else {
            scoped_class(&owner_comp.name, &el.tag, &el.id)
        };

        // Emit explicit styles on this element
        for style in &el.styles {
            self.emit_style_rule(file, owner_comp, root_class, &class_name, style);
        }

        // Apply any incoming explicit overrides targeting this element (empty path = self)
        let mut child_overrides = Vec::new();
        for (path, styles) in incoming_overrides {
            if path.is_empty() {
                for style in styles {
                    self.emit_style_rule(file, owner_comp, root_class, &class_name, style);
                }
            } else if el.name.as_deref() == Some(path[0].as_str()) {
                if path.len() == 1 {
                    for style in styles {
                        self.emit_style_rule(file, owner_comp, root_class, &class_name, style);
                    }
                } else {
                    child_overrides.push((path[1..].to_vec(), styles.clone()));
                }
            } else {
                child_overrides.push((path.clone(), styles.clone()));
            }
        }

        // Lower HTML attributes (excluding internal bindings)
        let mut attrs = BTreeMap::new();
        for (k, v) in &el.args {
            let resolved = self.graph.resolve_expr(file, v);
            attrs.insert(k.clone(), expr_to_plain_text(&resolved));
        }

        let mut children = Vec::new();
        for ch in &el.children {
            children.push(self.lower_child(
                file,
                owner_comp,
                ch,
                root_class,
                prop_bindings,
                slot_inserts,
                &child_overrides,
            ));
        }

        HtmlNode::Element {
            source_id: el.id.clone(),
            tag: el.tag.clone(),
            class_name,
            name: el.name.clone(),
            attrs,
            children,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_child(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        child: &ChildNode,
        root_class: &str,
        prop_bindings: &BTreeMap<String, String>,
        slot_inserts: &BTreeMap<String, Vec<HtmlNode>>,
        incoming_overrides: &[(Vec<String>, Vec<StyleBlock>)],
    ) -> HtmlNode {
        match child {
            ChildNode::Element(el) => self.lower_element(
                file,
                owner_comp,
                el,
                root_class,
                prop_bindings,
                slot_inserts,
                incoming_overrides,
            ),
            ChildNode::Text {
                id, value, styles, ..
            } => {
                let resolved = self.graph.resolve_expr(file, value);
                let text_val = match &resolved {
                    Expr::Keyword(k) if prop_bindings.contains_key(k) => {
                        prop_bindings.get(k).cloned().unwrap_or_default()
                    }
                    _ => expr_to_plain_text(&resolved),
                };
                let class_name = if styles.is_empty() {
                    None
                } else {
                    let cls = scoped_class(&owner_comp.name, "text", id);
                    for s in styles {
                        self.emit_style_rule(file, owner_comp, root_class, &cls, s);
                    }
                    Some(cls)
                };
                HtmlNode::Text {
                    source_id: id.clone(),
                    value: text_val,
                    class_name,
                }
            }
            ChildNode::Slot { name, children, .. } => {
                if let Some(inserted) = slot_inserts.get(name) {
                    if inserted.len() == 1 {
                        return inserted[0].clone();
                    }
                    return HtmlNode::SlotPlaceholder {
                        name: name.clone(),
                        fallback: inserted.clone(),
                    };
                }
                let fallback = children
                    .iter()
                    .map(|c| {
                        self.lower_child(
                            file,
                            owner_comp,
                            c,
                            root_class,
                            prop_bindings,
                            slot_inserts,
                            incoming_overrides,
                        )
                    })
                    .collect();
                HtmlNode::SlotPlaceholder {
                    name: name.clone(),
                    fallback,
                }
            }
            ChildNode::Insert { name, children, .. } => {
                let fallback = children
                    .iter()
                    .map(|c| {
                        self.lower_child(
                            file,
                            owner_comp,
                            c,
                            root_class,
                            prop_bindings,
                            slot_inserts,
                            incoming_overrides,
                        )
                    })
                    .collect();
                HtmlNode::SlotPlaceholder {
                    name: name.clone(),
                    fallback,
                }
            }
        }
    }

    fn emit_style_rule(
        &mut self,
        file: &str,
        owner_comp: &ComponentDecl,
        root_class: &str,
        elem_class: &str,
        style: &StyleBlock,
    ) {
        let flat = self.graph.flatten_style_block(file, style);
        if flat.is_empty() {
            return;
        }
        let declarations: Vec<(String, String)> = flat
            .into_iter()
            .map(|(k, v)| (k, format_css_value(&v)))
            .collect();

        if style.variant_combo.is_empty() {
            self.rules.push(CssRule {
                selector: format!(".{elem_class}"),
                media: None,
                declarations,
            });
            return;
        }

        // Resolve variant combo into explicit class selectors and/or trigger selectors (`:hover`, `@media`)
        let mut class_mods = Vec::new();
        let mut pseudo_mods = Vec::new();
        let mut media_queries = Vec::new();

        for vname in &style.variant_combo {
            class_mods.push(format!(".v-{}", sanitize_ident(vname)));
            // Inspect component variants for CSS triggers
            for vdecl in &owner_comp.variants {
                let triggers = match &vdecl.kind {
                    VariantKind::Boolean { name, triggers } if name == vname => triggers,
                    VariantKind::Exclusive {
                        states, triggers, ..
                    } if states.contains(vname) => triggers,
                    _ => continue,
                };
                for combo in triggers {
                    for atom in combo {
                        self.collect_css_trigger(
                            file,
                            atom,
                            &mut pseudo_mods,
                            &mut media_queries,
                        );
                    }
                }
            }
        }

        let mod_str = class_mods.join("");
        let selector = if elem_class == root_class {
            format!(".{root_class}{mod_str}")
        } else {
            format!(".{root_class}{mod_str} .{elem_class}")
        };
        self.rules.push(CssRule {
            selector,
            media: None,
            declarations: declarations.clone(),
        });

        // Also emit pseudo-selector (`:hover`, `:active`, etc.) or `@media` rule when triggered
        if !pseudo_mods.is_empty() || !media_queries.is_empty() {
            let pseudo_str = pseudo_mods.join("");
            let trig_selector = if elem_class == root_class {
                format!(".{root_class}{pseudo_str}")
            } else {
                format!(".{root_class}{pseudo_str} .{elem_class}")
            };
            let media = if media_queries.is_empty() {
                None
            } else {
                Some(media_queries.join(" and "))
            };
            self.rules.push(CssRule {
                selector: trig_selector,
                media,
                declarations,
            });
        }
    }

    fn collect_css_trigger(
        &self,
        file: &str,
        atom: &TriggerAtom,
        pseudo_mods: &mut Vec<String>,
        media_queries: &mut Vec<String>,
    ) {
        match atom {
            TriggerAtom::Str(s) => {
                let trimmed = s.trim();
                if let Some(mq) = trimmed.strip_prefix("@media") {
                    media_queries.push(mq.trim().to_string());
                } else if trimmed.starts_with(':') || trimmed.starts_with('[') {
                    pseudo_mods.push(trimmed.to_string());
                }
            }
            TriggerAtom::Reference(path) => {
                if let Some((target_file, trig)) = self.graph.resolve_trigger(file, path) {
                    for combo in &trig.combos {
                        for inner in combo {
                            self.collect_css_trigger(
                                &target_file,
                                inner,
                                pseudo_mods,
                                media_queries,
                            );
                        }
                    }
                }
            }
            TriggerAtom::Bool(_) => {}
        }
    }

    fn emit_component_transitions(
        &mut self,
        file: &str,
        comp: &ComponentDecl,
        root_class: &str,
    ) {
        for tr in &comp.transitions {
            let mut css_transition = None;
            for prop in &tr.props {
                let val = self.graph.resolve_expr(file, &prop.value);
                if prop.name == "motion" {
                    css_transition = Some(motion_expr_to_css_transition(&val));
                }
            }
            if let Some(t_val) = css_transition {
                self.rules.push(CssRule {
                    selector: format!(".{root_class}"),
                    media: None,
                    declarations: vec![("transition".to_string(), t_val)],
                });
            }
        }
    }

    fn emit_component_blends(&mut self, file: &str, comp: &ComponentDecl, root_class: &str) {
        for (idx, blend) in comp.blends.iter().enumerate() {
            if blend.stops.is_empty() {
                continue;
            }
            let kf_name = format!("pc_blend_{}_{idx}", sanitize_ident(&comp.name));
            let mut kf = format!("@keyframes {kf_name} {{\n");
            for stop in &blend.stops {
                let pct = match &stop.at {
                    Expr::Number(n) => (*n * 100.0).clamp(0.0, 100.0),
                    Expr::Measurement { value, unit } if unit == "%" => value.clamp(0.0, 100.0),
                    _ => 0.0,
                };
                // Collect root declarations for `stop.state`
                let mut decls = BTreeMap::new();
                if let Some(ref render) = comp.render {
                    for s in &render.styles {
                        if s.variant_combo.len() == 1 && s.variant_combo[0] == stop.state {
                            for (k, v) in self.graph.flatten_style_block(file, s) {
                                decls.insert(k, format_css_value(&v));
                            }
                        }
                    }
                }
                kf.push_str(&format!("  {}% {{\n", format_number(pct)));
                for (k, v) in decls {
                    kf.push_str(&format!("    {k}: {v};\n"));
                }
                kf.push_str("  }\n");
            }
            kf.push('}');
            self.keyframes.push(kf);

            let timeline = if blend.driver.contains("scroll") {
                "scroll()"
            } else {
                "view()"
            };
            self.rules.push(CssRule {
                selector: format!(".{root_class}"),
                media: None,
                declarations: vec![
                    ("animation".to_string(), format!("{kf_name} linear both")),
                    ("animation-timeline".to_string(), timeline.to_string()),
                ],
            });
        }
    }
}

/// Convert `spring(duration: 0.4s, bounce: 0.12)` into CSS `all 0.4s linear(...)` using
/// `dotwork_core::PhysicalSpring` (the exact same spring solver shared by Web/Swift/Android!).
pub fn motion_expr_to_css_transition(expr: &Expr) -> String {
    match expr {
        Expr::FunctionCall { name, args } if name == "spring" => {
            let mut duration = 0.45_f64;
            let mut bounce = 0.0_f64;
            for arg in args {
                match arg.name.as_deref() {
                    Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
                    Some("bounce") => bounce = arg.value.as_f64().unwrap_or(bounce),
                    None => {
                        if duration == 0.45 {
                            duration = expr_to_seconds(&arg.value).unwrap_or(duration);
                        }
                    }
                    _ => {}
                }
            }
            let linear = sample_spring_css_linear(duration, bounce, 20);
            format!("all {}s {linear}", format_number(duration))
        }
        Expr::FunctionCall { name, args } if name == "curve" => {
            let mut duration = 0.3_f64;
            let mut curve = "ease-out".to_string();
            for arg in args {
                match arg.name.as_deref() {
                    Some("duration") => duration = expr_to_seconds(&arg.value).unwrap_or(duration),
                    Some("curve") => {
                        if let Some(s) = arg.value.as_str_like() {
                            curve = css_curve_name(s).to_string();
                        }
                    }
                    _ => {}
                }
            }
            format!("all {}s {curve}", format_number(duration))
        }
        other => format!("all {}", format_css_value(other)),
    }
}

fn sample_spring_css_linear(duration: f64, bounce: f64, steps: usize) -> String {
    let dur = duration.max(0.05);
    let spring = PhysicalSpring::new(
        SpringState {
            value: 0.0,
            velocity: 0.0,
        },
        1.0,
        dur,
        bounce.clamp(-0.95, 0.95),
        None,
        1.0,
    );
    let n = steps.max(4);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = (i as f64 / n as f64) * dur;
        let sample = spring.evaluate(t);
        pts.push(format!("{:.4}", sample.value));
    }
    format!("linear({})", pts.join(", "))
}

fn css_curve_name(name: &str) -> &str {
    match name {
        "easeOut" | "ease_out" => "ease-out",
        "easeIn" | "ease_in" => "ease-in",
        "easeInOut" | "ease_in_out" => "ease-in-out",
        other => other,
    }
}

pub fn expr_to_seconds(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Number(n) => Some(*n),
        Expr::Measurement { value, unit } => match unit.as_str() {
            "s" => Some(*value),
            "ms" => Some(*value / 1000.0),
            _ => Some(*value),
        },
        _ => None,
    }
}

pub fn extract_frame_bounds(doc: Option<&DocComment>) -> Option<FrameBounds> {
    let ann = doc?.annotation("frame")?;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut width = 320.0;
    let mut height = 240.0;
    for arg in &ann.args {
        if let Some(v) = arg.value.as_f64() {
            match arg.name.as_deref() {
                Some("x") => x = v,
                Some("y") => y = v,
                Some("width") => width = v,
                Some("height") => height = v,
                _ => {}
            }
        }
    }
    Some(FrameBounds {
        x,
        y,
        width,
        height,
    })
}

fn format_css_value(expr: &Expr) -> String {
    match expr {
        Expr::RawCss(s) => s.clone(),
        Expr::Str(s) => format!("\"{s}\""),
        Expr::Var(path) => format!("var(--{})", path.segments.join("-")),
        other => format_expr(other),
    }
}

fn expr_to_plain_text(expr: &Expr) -> String {
    match expr {
        Expr::Str(s) | Expr::Keyword(s) | Expr::HexColor(s) | Expr::RawCss(s) => s.clone(),
        other => format_expr(other),
    }
}

fn scoped_class(comp: &str, tag: &str, id: &str) -> String {
    format!(
        "_pc_{}_{}_{}",
        sanitize_ident(comp),
        sanitize_ident(tag),
        sanitize_ident(id)
    )
}

fn sanitize_ident(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn render_css(rules: &[CssRule], keyframes: &[String]) -> String {
    let mut out = String::new();
    for rule in rules {
        if let Some(ref media) = rule.media {
            out.push_str(&format!("@media {media} {{\n"));
            out.push_str(&format!("  {} {{\n", rule.selector));
            for (k, v) in &rule.declarations {
                out.push_str(&format!("    {k}: {v};\n"));
            }
            out.push_str("  }\n}\n\n");
        } else {
            out.push_str(&format!("{} {{\n", rule.selector));
            for (k, v) in &rule.declarations {
                out.push_str(&format!("  {k}: {v};\n"));
            }
            out.push_str("}\n\n");
        }
    }
    for kf in keyframes {
        out.push_str(kf);
        out.push_str("\n\n");
    }
    out.trim_end().to_string() + "\n"
}

/// One-way React/TSX codegen from a lowered [`HtmlCssOutput`].
pub fn emit_react_tsx(output: &HtmlCssOutput, css_import_path: &str) -> String {
    let mut out = String::new();
    out.push_str("import React from \"react\";\n");
    out.push_str(&format!("import \"{css_import_path}\";\n\n"));

    for comp in &output.components {
        out.push_str(&format!("export interface {}Props {{\n", comp.name));
        for prop in &comp.props {
            let ts_ty = match prop.prop_type.as_str() {
                "number" => "number",
                "bool" | "boolean" => "boolean",
                _ => "string",
            };
            out.push_str(&format!("  {}?: {ts_ty};\n", prop.name));
        }
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    out.push_str(&format!("  {name}?: boolean;\n"));
                }
                VariantKind::Exclusive { group, states, .. } => {
                    let union = states
                        .iter()
                        .map(|s| format!("\"{s}\""))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    out.push_str(&format!("  {group}?: {union};\n"));
                }
            }
        }
        out.push_str("  className?: string;\n");
        out.push_str("  children?: React.ReactNode;\n");
        out.push_str("}\n\n");

        let export_kw = if comp.is_public { "export " } else { "" };
        out.push_str(&format!(
            "{export_kw}function {}(props: {}Props) {{\n",
            comp.name, comp.name
        ));
        out.push_str(&format!(
            "  const rootClasses = [\"{}\"",
            comp.root_class
        ));
        for v in &comp.variants {
            match &v.kind {
                VariantKind::Boolean { name, .. } => {
                    out.push_str(&format!(", props.{name} ? \"v-{}\" : \"\"", sanitize_ident(name)));
                }
                VariantKind::Exclusive { group, initial, .. } => {
                    out.push_str(&format!(
                        ", `v-${{props.{group} ?? \"{initial}\"}}`"
                    ));
                }
            }
        }
        out.push_str(", props.className].filter(Boolean).join(\" \");\n");
        out.push_str("  return (\n");
        write_jsx_node(&mut out, &comp.root, 2, true);
        out.push_str("  );\n}\n\n");
    }

    out
}

fn write_jsx_node(out: &mut String, node: &HtmlNode, indent_lvl: usize, is_root: bool) {
    let pad = "  ".repeat(indent_lvl);
    match node {
        HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            ..
        } => {
            out.push_str(&format!("{pad}<{tag} "));
            if is_root {
                out.push_str("className={rootClasses}");
            } else {
                out.push_str(&format!("className=\"{class_name}\""));
            }
            for (k, v) in attrs {
                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
            }
            if children.is_empty() {
                out.push_str(" />\n");
            } else {
                out.push_str(">\n");
                for ch in children {
                    write_jsx_node(out, ch, indent_lvl + 1, false);
                }
                out.push_str(&format!("{pad}</{tag}>\n"));
            }
        }
        HtmlNode::Text {
            value, class_name, ..
        } => {
            if let Some(cls) = class_name {
                out.push_str(&format!(
                    "{pad}<span className=\"{cls}\">{}</span>\n",
                    escape_html(value)
                ));
            } else {
                out.push_str(&format!("{pad}{}\n", escape_html(value)));
            }
        }
        HtmlNode::SlotPlaceholder { name, fallback } => {
            if name == "children" {
                out.push_str(&format!("{pad}{{props.children}}\n"));
            } else if fallback.is_empty() {
                out.push_str(&format!("{pad}{{/* slot: {name} */}}\n"));
            } else {
                for ch in fallback {
                    write_jsx_node(out, ch, indent_lvl, false);
                }
            }
        }
    }
}

/// Emit a self-contained HTML preview document with the lowered scoped CSS inline.
pub fn emit_html_preview(output: &HtmlCssOutput, title: &str) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\" />\n");
    out.push_str(&format!("  <title>{}</title>\n", escape_html(title)));
    out.push_str("  <style>\n");
    out.push_str("    body { margin: 0; background: #0a0a0c; color: #f5f5f7; font-family: system-ui, sans-serif; padding: 32px; display: flex; flex-wrap: wrap; gap: 24px; }\n");
    out.push_str(&output.css);
    out.push_str("  </style>\n</head>\n<body>\n");
    if output.frames.is_empty() {
        for comp in &output.components {
            write_html_node(&mut out, &comp.root, 1);
        }
    } else {
        for (_, node) in &output.frames {
            write_html_node(&mut out, node, 1);
        }
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn write_html_node(out: &mut String, node: &HtmlNode, indent_lvl: usize) {
    let pad = "  ".repeat(indent_lvl);
    match node {
        HtmlNode::Element {
            tag,
            class_name,
            attrs,
            children,
            ..
        } => {
            out.push_str(&format!("{pad}<{tag} class=\"{class_name}\""));
            for (k, v) in attrs {
                out.push_str(&format!(" {k}=\"{}\"", escape_html(v)));
            }
            out.push('>');
            if children.is_empty() {
                out.push_str(&format!("</{tag}>\n"));
            } else {
                out.push('\n');
                for ch in children {
                    write_html_node(out, ch, indent_lvl + 1);
                }
                out.push_str(&format!("{pad}</{tag}>\n"));
            }
        }
        HtmlNode::Text {
            value, class_name, ..
        } => {
            if let Some(cls) = class_name {
                out.push_str(&format!(
                    "{pad}<span class=\"{cls}\">{}</span>\n",
                    escape_html(value)
                ));
            } else {
                out.push_str(&format!("{pad}{}\n", escape_html(value)));
            }
        }
        HtmlNode::SlotPlaceholder { fallback, .. } => {
            for ch in fallback {
                write_html_node(out, ch, indent_lvl);
            }
        }
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
