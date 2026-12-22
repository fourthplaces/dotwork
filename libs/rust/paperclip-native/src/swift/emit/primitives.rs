use super::super::*;
use super::*;

impl<'a> SwiftCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_native_leaf_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        override_surface: &SwiftOverrideSurface,
        out: &mut String,
    ) -> bool {
        let pad = "    ".repeat(indent);

        // Native SwiftUI leaf primitives (`Spacer`, `Divider`, `Image`, shapes, `ProgressView`)
        match el.tag.as_str() {
            "Spacer" => {
                if let Some((_, v)) = el.args.iter().find(|(k, _)| k == "minLength") {
                    let expr = self.swift_expr_for_type(
                        file,
                        v,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                    out.push_str(&format!("{pad}Spacer(minLength: {expr})\n"));
                } else {
                    out.push_str(&format!("{pad}Spacer()\n"));
                }
                return true;
            }
            "Divider" => {
                out.push_str(&format!("{pad}Divider()"));
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Image" => {
                let sym_or_prop = |v: &Expr| -> String {
                    match v {
                        Expr::Keyword(name)
                            if comp.all_props().iter().any(|(_, p)| p.name == *name) =>
                        {
                            escape_swift_ident(name)
                        }
                        Expr::Reference(r)
                            if r.segments.len() == 1
                                && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
                        {
                            escape_swift_ident(&r.segments[0])
                        }
                        other => self.swift_expr_for_type(file, other, None),
                    }
                };
                if let Some((_, v)) = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemName" || k == "icon" || k == "symbol")
                {
                    let sym = sym_or_prop(v);
                    out.push_str(&format!("{pad}Image(systemName: {sym})"));
                } else if let Some((_, v)) = el.args.iter().find(|(k, _)| k == "name" || k == "src") {
                    let img = sym_or_prop(v);
                    out.push_str(&format!("{pad}Image({img})"));
                } else {
                    out.push_str(&format!("{pad}Image(systemName: \"sparkles\")"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "RoundedRectangle" => {
                let r = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "cornerRadius" || k == "radius")
                    .map(|(_, v)| {
                        self.swift_expr_for_type(
                            file,
                            v,
                            Some(&TypeExpr::Primitive {
                                primitive: PrimitiveType::Length,
                            }),
                        )
                    })
                    .unwrap_or_else(|| "12".to_string());
                let shape_ctor = format!("RoundedRectangle(cornerRadius: {r}, style: .continuous)");
                if let Some(fill_s) = self.swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["background", "backgroundColor", "fill"],
                    PrimitiveType::Color,
                    "Color.accentColor",
                    prop_types,
                ) {
                    out.push_str(&format!("{pad}{shape_ctor}\n{pad}.fill({fill_s})"));
                } else {
                    out.push_str(&format!("{pad}{shape_ctor}"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Circle" | "Capsule" | "Rectangle" => {
                let shape_ctor = format!("{}()", el.tag);
                if let Some(fill_s) = self.swift_layered_style_expr(
                    file,
                    comp,
                    el,
                    &["background", "backgroundColor", "fill"],
                    PrimitiveType::Color,
                    "Color.accentColor",
                    prop_types,
                ) {
                    out.push_str(&format!("{pad}{shape_ctor}\n{pad}.fill({fill_s})"));
                } else {
                    out.push_str(&format!("{pad}{shape_ctor}"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Label" => {
                let title = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "title" || k == "label" || k == "text")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Label\"".to_string());
                let icon = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemImage" || k == "systemName" || k == "icon")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"sparkles\"".to_string());
                out.push_str(&format!("{pad}Label({title}, systemImage: {icon})"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "AsyncImage" => {
                let url = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "url" || k == "src")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                out.push_str(&format!("{pad}AsyncImage(url: URL(string: {url}))"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "TextField" | "SecureField" => {
                let is_secure = el.tag == "SecureField";
                let ctor = if is_secure { "SecureField" } else { "TextField" };
                let placeholder = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "placeholder" || k == "prompt" || k == "label")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| if is_secure { "\"Password\"" } else { "\"Search\"" }.to_string());
                let text_val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let (binding_param, submit_param) = {
                    let inter = self.current_interactions.borrow();
                    (
                        inter.element_primary.get(&el.id).cloned(),
                        inter.element_submit.get(&el.id).cloned(),
                    )
                };
                let sig_inputs: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "input" | "change"))
                    .map(|s| format!("on{}", sanitize_swift_type_name(&s.target)))
                    .collect();
                let sig_commits: Vec<(String, bool)> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "commit" | "submit"))
                    .map(|s| {
                        let has_params = comp
                            .signals
                            .iter()
                            .find(|d| d.name == s.target)
                            .is_some_and(|d| !d.params.is_empty());
                        (format!("on{}", sanitize_swift_type_name(&s.target)), has_params)
                    })
                    .collect();
                let sig_disabled: Vec<String> = {
                    let mut d = Vec::new();
                    for s in &el.signals {
                        let name = format!("{}Disabled", escape_swift_ident(&s.target));
                        if !d.contains(&name) {
                            d.push(name);
                        }
                    }
                    d
                };
                if !sig_inputs.is_empty() {
                    let calls: Vec<String> = sig_inputs.iter().map(|cb| format!("{cb}?($0)")).collect();
                    out.push_str(&format!(
                        "{pad}{ctor}({placeholder}, text: Binding(get: {{ {text_val} }}, set: {{ {} }}))",
                        calls.join("; ")
                    ));
                } else if let Some(bind) = binding_param {
                    out.push_str(&format!(
                        "{pad}{ctor}({placeholder}, text: {bind} ?? .constant({text_val}))"
                    ));
                } else {
                    out.push_str(&format!("{pad}{ctor}({placeholder}, text: .constant({text_val}))"));
                }
                if let Some((_, submit)) = el.args.iter().find(|(k, _)| k == "submitLabel") {
                    if let Some(s) = submit.as_str_like() {
                        out.push_str(&format!("\n{pad}.submitLabel(.{})", swift_case_ident(s)));
                    }
                }
                if !sig_commits.is_empty() {
                    let calls: Vec<String> = sig_commits
                        .iter()
                        .map(|(cb, has_p)| if *has_p { format!("{cb}?({text_val})") } else { format!("{cb}?()") })
                        .collect();
                    out.push_str(&format!("\n{pad}.onSubmit {{ {} }}", calls.join("; ")));
                } else if let Some(on_sub) = submit_param {
                    out.push_str(&format!("\n{pad}.onSubmit {{ {on_sub}?() }}"));
                }
                if !sig_disabled.is_empty() {
                    out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "TextEditor" => {
                let text_val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                if let Some(bind) = binding_param {
                    out.push_str(&format!(
                        "{pad}TextEditor(text: {bind} ?? .constant({text_val}))"
                    ));
                } else {
                    out.push_str(&format!("{pad}TextEditor(text: .constant({text_val}))"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Stepper" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Count\"".to_string());
                let val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let value_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant(Int({val}))")
                } else {
                    format!(".constant(Int({val}))")
                };
                let min_v = el.args.iter().find(|(k, _)| k == "min").and_then(|(_, v)| v.as_f64());
                let max_v = el.args.iter().find(|(k, _)| k == "max").and_then(|(_, v)| v.as_f64());
                let step_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|s| s.round() as i64)
                    .filter(|s| *s > 0);
                match (min_v, max_v, step_v) {
                    (Some(lo), Some(hi), Some(st)) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, in: {}...{}, step: {st})",
                            lo.round() as i64,
                            hi.round() as i64
                        ));
                    }
                    (Some(lo), Some(hi), None) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, in: {}...{})",
                            lo.round() as i64,
                            hi.round() as i64
                        ));
                    }
                    (_, _, Some(st)) => {
                        out.push_str(&format!(
                            "{pad}Stepper({label}, value: {value_binding}, step: {st})"
                        ));
                    }
                    _ => {
                        out.push_str(&format!("{pad}Stepper({label}, value: {value_binding})"));
                    }
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Toggle" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Toggle\"".to_string());
                let is_on = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "isOn" || k == "checked" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Bool })))
                    .unwrap_or_else(|| "false".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                if let Some(bind) = binding_param {
                    out.push_str(&format!("{pad}Toggle({label}, isOn: {bind} ?? .constant({is_on}))"));
                } else {
                    out.push_str(&format!("{pad}Toggle({label}, isOn: .constant({is_on}))"));
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Slider" => {
                let val = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0.5".to_string());
                let min_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "min")
                    .and_then(|(_, v)| v.as_f64())
                    .unwrap_or(0.0);
                let max_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "max")
                    .and_then(|(_, v)| v.as_f64())
                    .unwrap_or(1.0);
                let step_v = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .filter(|s| *s > 0.0);
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let value_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant(Double({val}))")
                } else {
                    format!(".constant(Double({val}))")
                };
                if let Some(st) = step_v {
                    out.push_str(&format!(
                        "{pad}Slider(value: {value_binding}, in: {}...{}, step: {})",
                        format_swift_float(min_v),
                        format_swift_float(max_v),
                        format_swift_float(st)
                    ));
                } else {
                    out.push_str(&format!(
                        "{pad}Slider(value: {value_binding}, in: {}...{})",
                        format_swift_float(min_v),
                        format_swift_float(max_v)
                    ));
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Button" => {
                let role_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "role")
                    .and_then(|(_, v)| v.as_str_like())
                    .map(|r| format!("role: .{}, ", swift_case_ident(r)))
                    .unwrap_or_default();
                let sig_presses: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                    .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                    .collect();
                let sig_disabled: Vec<String> = {
                    let mut d = Vec::new();
                    for s in &el.signals {
                        let name = format!("{}Disabled", escape_swift_ident(&s.target));
                        if !d.contains(&name) {
                            d.push(name);
                        }
                    }
                    d
                };
                let action_body = if !sig_presses.is_empty() {
                    format!("{{ {} }}", sig_presses.join("; "))
                } else {
                    self.current_interactions
                        .borrow()
                        .element_primary
                        .get(&el.id)
                        .map(|act| format!("{{ {act}?() }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                if el.children.is_empty() {
                    let lbl = el
                        .args
                        .iter()
                        .find(|(k, _)| k == "label" || k == "title")
                        .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                        .unwrap_or_else(|| "\"Button\"".to_string());
                    out.push_str(&format!("{pad}Button({lbl}, {role_arg}action: {action_body})"));
                } else {
                    out.push_str(&format!("{pad}Button({role_arg}action: {action_body}) {{\n"));
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                    out.push_str(&format!("{pad}}}"));
                }
                if let Some((_, bs)) = el.args.iter().find(|(k, _)| k == "buttonStyle") {
                    if let Some(s) = bs.as_str_like() {
                        let style_s = match s.trim() {
                            "borderedProminent" | "prominent" | "primary" => ".borderedProminent",
                            "bordered" | "secondary" => ".bordered",
                            "borderless" => ".borderless",
                            _ => ".plain",
                        };
                        out.push_str(&format!("\n{pad}.buttonStyle({style_s})"));
                    }
                }
                if let Some((_, cs)) = el.args.iter().find(|(k, _)| k == "controlSize") {
                    if let Some(s) = cs.as_str_like() {
                        out.push_str(&format!("\n{pad}.controlSize(.{})", swift_case_ident(s)));
                    }
                }
                if let Some((_, tint)) = el.args.iter().find(|(k, _)| k == "tint") {
                    let t_s = self.swift_prop_or_expr(file, comp, tint, Some(&TypeExpr::Primitive { primitive: PrimitiveType::Color }));
                    out.push_str(&format!("\n{pad}.tint({t_s})"));
                }
                if !sig_disabled.is_empty() {
                    out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Picker" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Select\"".to_string());
                let sel = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "selection" || k == "value")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"0\"".to_string());
                let binding_param = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .cloned();
                let sel_binding = if let Some(bind) = binding_param {
                    format!("{bind} ?? .constant({sel})")
                } else {
                    format!(".constant({sel})")
                };
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                out.push_str(&format!("{pad}Picker({label}, selection: {sel_binding}) {{\n"));
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}    Text({sel}).tag({sel})\n"));
                } else {
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                }
                out.push_str(&format!("{pad}}}"));
                if let Some((_, ps)) = el.args.iter().find(|(k, _)| k == "pickerStyle") {
                    if let Some(s) = ps.as_str_like() {
                        let style_s = match s.trim() {
                            "segmented" => ".segmented",
                            "inline" => ".inline",
                            _ => ".menu",
                        };
                        out.push_str(&format!("\n{pad}.pickerStyle({style_s})"));
                    }
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "Text" if el.args.iter().any(|(k, _)| k == "tag")
                && el.children.len() == 1
                && matches!(el.children[0], ChildNode::Text { .. }) =>
            {
                if let ChildNode::Text { value, .. } = &el.children[0] {
                    let txt = self.swift_prop_or_expr(file, comp, value, None);
                    out.push_str(&format!("{pad}Text({txt})"));
                    if let Some((_, tag_v)) = el.args.iter().find(|(k, _)| k == "tag") {
                        let tg = self.swift_prop_or_expr(file, comp, tag_v, None);
                        out.push_str(&format!("\n{pad}.tag({tg})"));
                    }
                    self.emit_style_modifiers(
                        StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                        out,
                    );
                    self.emit_node_tracking(file, &el.id, false, indent, out);
                    out.push('\n');
                    return true;
                }
            }
            "Menu" => {
                let label = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Options\"".to_string());
                let icon_opt = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "systemImage" || k == "systemName" || k == "icon")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None));
                let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
                if let Some(icon) = icon_opt {
                    out.push_str(&format!("{pad}Menu({label}, systemImage: {icon}) {{\n"));
                } else {
                    out.push_str(&format!("{pad}Menu({label}) {{\n"));
                }
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}    EmptyView()\n"));
                } else {
                    for c in &el.children {
                        self.emit_child_view(
                            file, comp, c, indent + 1, prop_types, override_surface, this_override_field, out,
                        );
                    }
                }
                out.push_str(&format!("{pad}}}"));
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "DotworkView" => {
                self.uses_dotwork_view.set(true);
                let bundle = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "bundle" || k == "bundleName" || k == "name")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"agent-thinking\"".to_string());
                out.push_str(&format!("{pad}DotworkView({bundle})"));
                // Support direct reactive theme color tokens (`accentRole: t.accent`) -> `_pcEnvTheme.hex("accent")`
                // as well as explicit hex string props (`accentRole: accentHex`).
                let resolve_role_hex = |v: &Expr| -> String {
                    if let Expr::Var(path) | Expr::Reference(path) = v {
                        if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                            let tail_key = if path.segments.len() >= 3 {
                                path.segments[1..].join(".")
                            } else {
                                path.segments.join(".")
                            };
                            let last_key = path
                                .segments
                                .last()
                                .cloned()
                                .unwrap_or_else(|| tok.name.clone());
                            if let Some(env_info) = self.env_themes.get(&tok_file) {
                                if let Some(field) = env_info
                                    .fields
                                    .get(&tail_key)
                                    .or_else(|| env_info.fields.get(&last_key))
                                    .or_else(|| env_info.fields.get(&tok.name))
                                {
                                    return format!("{}.hex(\"{field}\")", env_info.var_name);
                                }
                            }
                            let resolved = self.graph.resolve_expr(file, v);
                            if let Some(hex) = color_expr_to_hex(&resolved) {
                                return format!("\"{hex}\"");
                            }
                        }
                    }
                    self.swift_prop_or_expr(file, comp, v, None)
                };
                if let Some((_, accent)) = el.args.iter().find(|(k, _)| k == "accentRole") {
                    let a_s = resolve_role_hex(accent);
                    out.push_str(&format!("\n{pad}.role(\"accent\", {a_s})"));
                }
                if let Some((_, ground)) = el.args.iter().find(|(k, _)| k == "groundRole") {
                    let g_s = resolve_role_hex(ground);
                    out.push_str(&format!("\n{pad}.role(\"ground\", {g_s})"));
                }
                if let Some((_, scene)) = el.args.iter().find(|(k, _)| k == "scene") {
                    let sc = self.swift_prop_or_expr(file, comp, scene, None);
                    out.push_str(&format!("\n{pad}.scene({sc})"));
                }
                if let Some((_, calm)) = el.args.iter().find(|(k, _)| k == "calm") {
                    let c_expr = self.swift_prop_or_expr(file, comp, calm, None);
                    out.push_str(&format!("\n{pad}.calm({c_expr})"));
                } else {
                    out.push_str(&format!("\n{pad}.calm(_pcReduceMotion)"));
                }
                if let Some((_, fallback)) = el.args.iter().find(|(k, _)| k == "fallback") {
                    let fb = self.swift_prop_or_expr(file, comp, fallback, None);
                    out.push_str(&format!("\n{pad}.fallback({fb})"));
                }
                self.emit_style_modifiers(
                    StyleModifierTarget { file, comp, el, indent, prop_types, override_surface },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            "ProgressView" => {
                let num_or_prop = |v: &Expr| -> String {
                    match v {
                        Expr::Keyword(name)
                            if comp.all_props().iter().any(|(_, p)| p.name == *name) =>
                        {
                            escape_swift_ident(name)
                        }
                        Expr::Reference(r)
                            if r.segments.len() == 1
                                && comp.all_props().iter().any(|(_, p)| p.name == r.segments[0]) =>
                        {
                            escape_swift_ident(&r.segments[0])
                        }
                        other => self.swift_expr_for_type(file, other, None),
                    }
                };
                let val_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| num_or_prop(v));
                let tot_arg = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "total")
                    .map(|(_, v)| num_or_prop(v));
                match (val_arg, tot_arg) {
                    (Some(v), Some(t)) => {
                        out.push_str(&format!("{pad}ProgressView(value: Double({v}), total: Double({t}))"));
                    }
                    (Some(v), None) => {
                        out.push_str(&format!("{pad}ProgressView(value: Double({v}))"));
                    }
                    _ => out.push_str(&format!("{pad}ProgressView()")),
                }
                self.emit_style_modifiers(
                    StyleModifierTarget {
                        file,
                        comp,
                        el,
                        indent,
                        prop_types,
                        override_surface,
                    },
                    out,
                );
                self.emit_node_tracking(file, &el.id, false, indent, out);
                out.push('\n');
                return true;
            }
            _ => {}
        }
        false
    }
}
