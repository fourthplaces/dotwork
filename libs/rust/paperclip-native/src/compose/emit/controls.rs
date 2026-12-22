use super::super::*;
use super::*;

impl<'a> ComposeCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_native_material_element(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        base: &BTreeMap<String, Expr>,
        merged_typo: &ResolvedTypography<'_>,
        override_surface: &ComposeOverrideSurface,
        motion_plan: &ComposeMotionPlan,
        this_override_field: Option<&str>,
        styles: &ComposeElementStyles,
        out: &mut String,
    ) -> bool {
        let pad = "    ".repeat(indent);
        let ComposeElementStyles {
            mod_chain,
            ov_patch,
            resolved_radius,
            resolved_bg,
            resolved_fg,
            resolved_tint,
            resolved_border_color,
            resolved_border_width,
            resolved_gap,
            resolved_padding,
        } = styles;

        // Native Material 3 interactive controls wired directly to named-layer callbacks & native M3 styling
        match el.tag.as_str() {
            "Button" => {
                self.require_import("androidx.compose.material3.Button");
                let sig_presses: Vec<String> = el
                    .signals
                    .iter()
                    .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                    .map(|s| format!("on{}?.invoke()", pascal_case(&s.target)))
                    .collect();
                let mut sig_disabled = Vec::new();
                for s in &el.signals {
                    let name = format!("{}Disabled", s.target);
                    if !sig_disabled.contains(&name) {
                        sig_disabled.push(name);
                    }
                }
                let on_click = if !sig_presses.is_empty() {
                    format!("{{ {} }}", sig_presses.join("; "))
                } else {
                    self.current_interactions
                        .borrow()
                        .element_primary
                        .get(&el.id)
                        .map(|cb| format!("{{ {cb}?.invoke() }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let mut btn_args = vec![
                    format!("onClick = {on_click}"),
                    format!("modifier = {mod_chain}"),
                ];
                if !sig_disabled.is_empty() {
                    btn_args.push(format!("enabled = !({})", sig_disabled.join(" || ")));
                }
                if let Some(ref r) = resolved_radius {
                    btn_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                let container_color = resolved_bg.as_deref().or(resolved_tint.as_deref());
                if container_color.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.ButtonDefaults");
                    let mut color_args = Vec::new();
                    if let Some(bg) = container_color {
                        color_args.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        color_args.push(format!("contentColor = {fg}"));
                    }
                    btn_args.push(format!(
                        "colors = ButtonDefaults.buttonColors({})",
                        color_args.join(", ")
                    ));
                }
                if let Some(ref p) = resolved_padding {
                    if let Some(ref ovp) = ov_patch {
                        btn_args.push(format!("contentPadding = {ovp}.resolvedPadding({p})"));
                    } else {
                        btn_args.push(format!("contentPadding = {p}"));
                    }
                }
                out.push_str(&format!("{pad}Button({}) {{\n", btn_args.join(", ")));
                if el.children.is_empty() {
                    let lbl = el
                        .args
                        .iter()
                        .find(|(k, _)| k == "label" || k == "title")
                        .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                        .unwrap_or_else(|| "\"Button\"".to_string());
                    out.push_str(&format!("{pad}    Text(text = {lbl})\n"));
                } else {
                    for c in &el.children {
                        self.emit_child(
                            file,
                            comp,
                            c,
                            indent + 1,
                            &merged_typo,
                            override_surface,
                            motion_plan,
                            this_override_field,
                            out,
                        );
                    }
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "TextField" => {
                self.require_import("androidx.compose.material3.OutlinedTextField");
                let value_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "text" || k == "value")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"\"".to_string());
                let placeholder_opt = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "placeholder" || k == "prompt" || k == "label")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let (on_change_cb, on_submit_cb) = {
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
                    .map(|s| format!("on{}?.invoke(it)", pascal_case(&s.target)))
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
                        (format!("on{}", pascal_case(&s.target)), has_params)
                    })
                    .collect();
                let mut sig_disabled = Vec::new();
                for s in &el.signals {
                    let name = format!("{}Disabled", s.target);
                    if !sig_disabled.contains(&name) {
                        sig_disabled.push(name);
                    }
                }
                let on_change = if !sig_inputs.is_empty() {
                    format!("{{ {} }}", sig_inputs.join("; "))
                } else {
                    on_change_cb
                        .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                        .unwrap_or_else(|| "{}".to_string())
                };
                let mut tf_args = vec![
                    format!("value = {value_expr}"),
                    format!("onValueChange = {on_change}"),
                    format!("modifier = {mod_chain}"),
                    "singleLine = true".to_string(),
                ];
                if !sig_disabled.is_empty() {
                    tf_args.push(format!("enabled = !({})", sig_disabled.join(" || ")));
                }
                if let Some(ph) = placeholder_opt {
                    tf_args.push(format!("placeholder = {{ Text(text = {ph}) }}"));
                }
                if let Some(ref r) = resolved_radius {
                    tf_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if resolved_bg.is_some() || resolved_fg.is_some() || resolved_tint.is_some() {
                    self.require_import("androidx.compose.material3.OutlinedTextFieldDefaults");
                    let mut c_args = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        c_args.push(format!("focusedContainerColor = {bg}"));
                        c_args.push(format!("unfocusedContainerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        c_args.push(format!("focusedTextColor = {fg}"));
                        c_args.push(format!("unfocusedTextColor = {fg}"));
                    }
                    if let Some(ref tint) = resolved_tint {
                        c_args.push(format!("focusedBorderColor = {tint}"));
                        c_args.push(format!("cursorColor = {tint}"));
                    }
                    tf_args.push(format!(
                        "colors = OutlinedTextFieldDefaults.colors({})",
                        c_args.join(", ")
                    ));
                }
                if let Some((_, submit)) = el.args.iter().find(|(k, _)| k == "submitLabel") {
                    if let Some(s) = submit.as_str_like() {
                        self.require_import("androidx.compose.foundation.text.KeyboardOptions");
                        self.require_import("androidx.compose.ui.text.input.ImeAction");
                        let ime = match s.trim().to_ascii_lowercase().as_str() {
                            "send" => "ImeAction.Send",
                            "search" => "ImeAction.Search",
                            "go" => "ImeAction.Go",
                            "next" => "ImeAction.Next",
                            _ => "ImeAction.Done",
                        };
                        tf_args.push(format!("keyboardOptions = KeyboardOptions(imeAction = {ime})"));
                    }
                }
                if !sig_commits.is_empty() {
                    self.require_import("androidx.compose.foundation.text.KeyboardActions");
                    let calls: Vec<String> = sig_commits
                        .iter()
                        .map(|(cb, has_p)| if *has_p { format!("{cb}?.invoke({value_expr})") } else { format!("{cb}?.invoke()") })
                        .collect();
                    tf_args.push(format!(
                        "keyboardActions = KeyboardActions(onAny = {{ {} }})",
                        calls.join("; ")
                    ));
                } else if let Some(sub_cb) = on_submit_cb {
                    self.require_import("androidx.compose.foundation.text.KeyboardActions");
                    tf_args.push(format!(
                        "keyboardActions = KeyboardActions(onAny = {{ {sub_cb}?.invoke() }})"
                    ));
                }
                out.push_str(&format!("{pad}OutlinedTextField({})\n", tf_args.join(", ")));
                return true;
            }
            "Switch" => {
                self.require_import("androidx.compose.material3.Switch");
                let checked_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "checked" || k == "isOn" || k == "value")
                    .map(|(_, v)| {
                        self.kotlin_prop_or_expr(
                            file,
                            comp,
                            v,
                            Some(&TypeExpr::Primitive {
                                primitive: PrimitiveType::Bool,
                            }),
                        )
                    })
                    .unwrap_or_else(|| "false".to_string());
                let on_checked = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sw_args = vec![
                    format!("checked = {checked_expr}"),
                    format!("onCheckedChange = {on_checked}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(accent) = resolved_tint
                    .as_deref()
                    .or(resolved_bg.as_deref())
                    .or(resolved_fg.as_deref())
                {
                    self.require_import("androidx.compose.material3.SwitchDefaults");
                    sw_args.push(format!(
                        "colors = SwitchDefaults.colors(checkedTrackColor = {accent})"
                    ));
                }
                out.push_str(&format!("{pad}Switch({})\n", sw_args.join(", ")));
                return true;
            }
            "Slider" => {
                self.require_import("androidx.compose.material3.Slider");
                let val_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "value")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "0.5f".to_string());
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
                let on_change = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke(it) }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sl_args = vec![
                    format!("value = ({val_expr}).toFloat()"),
                    format!("onValueChange = {on_change}"),
                    format!("valueRange = {}f..{}f", format_num(min_v), format_num(max_v)),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(step) = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "step")
                    .and_then(|(_, v)| v.as_f64())
                    .filter(|s| *s > 0.0 && max_v > min_v)
                {
                    let steps = (((max_v - min_v) / step).round() as i64).saturating_sub(1).max(0);
                    sl_args.push(format!("steps = {steps}"));
                }
                if let Some(accent) = resolved_tint
                    .as_deref()
                    .or(resolved_bg.as_deref())
                    .or(resolved_fg.as_deref())
                {
                    self.require_import("androidx.compose.material3.SliderDefaults");
                    sl_args.push(format!(
                        "colors = SliderDefaults.colors(thumbColor = {accent}, activeTrackColor = {accent})"
                    ));
                }
                out.push_str(&format!("{pad}Slider({})\n", sl_args.join(", ")));
                return true;
            }
            "Spacer" => {
                out.push_str(&format!("{pad}Spacer(modifier = {mod_chain})\n"));
                return true;
            }
            "HorizontalDivider" => {
                self.require_import("androidx.compose.material3.HorizontalDivider");
                let mut dv_args = vec![format!("modifier = {mod_chain}")];
                if let Some((_, th)) = el.args.iter().find(|(k, _)| k == "thickness") {
                    let th_s = self.kotlin_prop_or_expr(
                        file,
                        comp,
                        th,
                        Some(&TypeExpr::Primitive {
                            primitive: PrimitiveType::Length,
                        }),
                    );
                    dv_args.push(format!("thickness = {th_s}"));
                }
                if let Some(c) = resolved_fg.as_deref().or(resolved_bg.as_deref()) {
                    dv_args.push(format!("color = {c}"));
                }
                out.push_str(&format!("{pad}HorizontalDivider({})\n", dv_args.join(", ")));
                return true;
            }
            "CircularProgressIndicator" => {
                self.require_import("androidx.compose.material3.CircularProgressIndicator");
                let mut cp_args = Vec::new();
                if let Some((_, p)) = el.args.iter().find(|(k, _)| k == "progress" || k == "value") {
                    let p_s = self.kotlin_prop_or_expr(file, comp, p, None);
                    cp_args.push(format!("progress = {{ ({p_s}).toFloat() }}"));
                }
                cp_args.push(format!("modifier = {mod_chain}"));
                if let Some(c) = resolved_tint.as_deref().or(resolved_fg.as_deref()) {
                    cp_args.push(format!("color = {c}"));
                }
                out.push_str(&format!(
                    "{pad}CircularProgressIndicator({})\n",
                    cp_args.join(", ")
                ));
                return true;
            }
            "Icon" => {
                self.require_import("androidx.compose.material3.Icon");
                self.require_import("androidx.compose.material.icons.Icons");
                let raw_icon_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "name" | "icon" | "material" | "symbol" | "systemName" | "imageVector"
                        )
                    })
                    .map(|(_, v)| v);
                let chain = self.effective_target_chain();
                let material_name = raw_icon_expr
                    .and_then(|v| resolve_material_icon_name(self.graph, file, v, &chain))
                    .unwrap_or_else(|| "Star".to_string());
                self.require_import(format!("androidx.compose.material.icons.rounded.{material_name}"));
                let content_desc = el
                    .args
                    .iter()
                    .find(|(k, _)| {
                        matches!(
                            k.as_str(),
                            "contentDescription" | "accessibilityLabel" | "aria-label" | "label" | "alt"
                        )
                    })
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "null".to_string());
                let mut icon_args = vec![
                    format!("imageVector = Icons.Rounded.{material_name}"),
                    format!("contentDescription = {content_desc}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(tint) = resolved_tint.as_deref().or(resolved_fg.as_deref()) {
                    icon_args.push(format!("tint = {tint}"));
                }
                out.push_str(&format!("{pad}Icon({})\n", icon_args.join(", ")));
                return true;
            }
            "Image" => {
                self.require_import("androidx.compose.foundation.Image");
                self.require_import("androidx.compose.ui.res.painterResource");
                let res_name = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "src" | "painter" | "name" | "resource"))
                    .and_then(|(_, v)| {
                        let resolved = paperclip::resolve_select_expr(
                            &self.graph.resolve_expr(file, v),
                            &self.effective_target_chain(),
                        );
                        resolved.as_str_like().map(str::to_string)
                    })
                    .unwrap_or_else(|| "ic_placeholder".to_string());
                let safe_res: String = res_name
                    .rsplit('/')
                    .next()
                    .unwrap_or(&res_name)
                    .split('.')
                    .next()
                    .unwrap_or("ic_placeholder")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                    .collect();
                let drawable = if safe_res.is_empty() {
                    "ic_placeholder".to_string()
                } else {
                    safe_res
                };
                let content_desc = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "contentDescription" | "alt" | "label"))
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "null".to_string());
                let mut im_args = vec![
                    format!("painter = painterResource(id = R.drawable.{drawable})"),
                    format!("contentDescription = {content_desc}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some((_, scale)) = el.args.iter().find(|(k, _)| k == "contentScale") {
                    if let Some(s) = scale.as_str_like() {
                        self.require_import("androidx.compose.ui.layout.ContentScale");
                        let cs = match s.trim().to_ascii_lowercase().as_str() {
                            "fit" | "contain" => "ContentScale.Fit",
                            "fillbounds" | "stretch" => "ContentScale.FillBounds",
                            _ => "ContentScale.Crop",
                        };
                        im_args.push(format!("contentScale = {cs}"));
                    }
                }
                out.push_str(&format!("{pad}Image({})\n", im_args.join(", ")));
                return true;
            }
            "DotworkView" => {
                let bundle = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "bundle" || k == "bundleName" || k == "name")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"default\"".to_string());
                let mut args_out = vec![format!("bundleName = {bundle}")];
                let mut role_pairs = Vec::new();
                let color_to_hex_kt = |kt_color_expr: String| -> String {
                    format!(
                        "{kt_color_expr}.let {{ c -> \"#%02X%02X%02X\".format((c.red * 255).toInt(), (c.green * 255).toInt(), (c.blue * 255).toInt()) }}"
                    )
                };
                let resolve_compose_role_hex = |v: &Expr| -> String {
                    if let Expr::Var(path) | Expr::Reference(path) = v {
                        if let Some((tok_file, tok)) = self.graph.resolve_token(file, path) {
                            let key = path
                                .segments
                                .last()
                                .cloned()
                                .unwrap_or_else(|| tok.name.clone());
                            if self.in_composable_body.get() {
                                if let Some(env_info) = self.env_themes.get(&tok_file) {
                                    if let Some(field) = env_info
                                        .fields
                                        .get(&key)
                                        .or_else(|| env_info.fields.get(&tok.name))
                                    {
                                        return color_to_hex_kt(format!(
                                            "{}.current.{field}",
                                            env_info.local_name
                                        ));
                                    }
                                }
                            }
                        }
                        if path.segments.len() == 1 {
                            let pname = &path.segments[0];
                            let is_color_prop = comp.all_props().iter().any(|(_, p)| {
                                p.name == *pname
                                    && matches!(
                                        p.type_expr,
                                        Some(TypeExpr::Primitive {
                                            primitive: PrimitiveType::Color
                                        })
                                    )
                            });
                            if is_color_prop {
                                let kt_expr = self.kotlin_prop_or_expr(file, comp, v, None);
                                return color_to_hex_kt(kt_expr);
                            }
                        }
                    }
                    let resolved = self.graph.resolve_expr(file, v);
                    if let Some(hex) = crate::color::color_expr_to_hex(&resolved) {
                        return format!("\"{}\"", hex.replace('"', "\\\""));
                    }
                    self.kotlin_prop_or_expr(file, comp, v, None)
                };
                if let Some((_, accent)) = el.args.iter().find(|(k, _)| k == "accentRole") {
                    role_pairs.push(format!("\"accent\" to {}", resolve_compose_role_hex(accent)));
                }
                if let Some((_, ground)) = el.args.iter().find(|(k, _)| k == "groundRole") {
                    role_pairs.push(format!("\"ground\" to {}", resolve_compose_role_hex(ground)));
                }
                if !role_pairs.is_empty() {
                    args_out.push(format!("roles = mapOf({})", role_pairs.join(", ")));
                }
                if let Some((_, scene)) = el.args.iter().find(|(k, _)| k == "scene") {
                    args_out.push(format!(
                        "scene = {}",
                        self.kotlin_prop_or_expr(file, comp, scene, None)
                    ));
                }
                if let Some((_, calm)) = el.args.iter().find(|(k, _)| k == "calm") {
                    args_out.push(format!(
                        "calm = {}",
                        self.kotlin_prop_or_expr(file, comp, calm, None)
                    ));
                }
                if let Some((_, fallback)) = el.args.iter().find(|(k, _)| k == "fallback") {
                    args_out.push(format!(
                        "fallback = {}",
                        self.kotlin_prop_or_expr(file, comp, fallback, None)
                    ));
                }
                args_out.push(format!("modifier = {mod_chain}"));
                out.push_str(&format!("{pad}DotworkView({})\n", args_out.join(", ")));
                return true;
            }
            "Box" => {
                let mut box_args = vec![format!("modifier = {mod_chain}")];
                if let Some(align) = compose_box_alignment(base) {
                    self.require_import("androidx.compose.ui.Alignment");
                    box_args.push(format!("contentAlignment = {align}"));
                }
                out.push_str(&format!("{pad}Box({}) {{\n", box_args.join(", ")));
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 1,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "Surface" => {
                self.require_import("androidx.compose.material3.Surface");
                let mut sf_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref r) = resolved_radius {
                    sf_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if let Some(ref bg) = resolved_bg {
                    sf_args.push(format!("color = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    sf_args.push(format!("contentColor = {fg}"));
                }
                if let Some(ref bc) = resolved_border_color {
                    self.require_import("androidx.compose.foundation.BorderStroke");
                    let bw = resolved_border_width.as_deref().unwrap_or("1.dp");
                    sf_args.push(format!("border = BorderStroke({bw}, {bc})"));
                }
                out.push_str(&format!("{pad}Surface({}) {{\n", sf_args.join(", ")));
                let inner_indent = if let Some(ref p) = resolved_padding {
                    let pad_expr = ov_patch
                        .as_deref()
                        .map(|ovp| format!("{ovp}.resolvedPadding({p})"))
                        .unwrap_or_else(|| p.clone());
                    out.push_str(&format!(
                        "{pad}    Box(modifier = Modifier.padding({pad_expr})) {{\n"
                    ));
                    indent + 2
                } else {
                    indent + 1
                };
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        inner_indent,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                if resolved_padding.is_some() {
                    out.push_str(&format!("{pad}    }}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "Card" => {
                self.require_import("androidx.compose.material3.Card");
                let mut cd_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref r) = resolved_radius {
                    cd_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if resolved_bg.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.CardDefaults");
                    let mut c_args = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        c_args.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        c_args.push(format!("contentColor = {fg}"));
                    }
                    cd_args.push(format!("colors = CardDefaults.cardColors({})", c_args.join(", ")));
                }
                if let Some(ref bc) = resolved_border_color {
                    self.require_import("androidx.compose.foundation.BorderStroke");
                    let bw = resolved_border_width.as_deref().unwrap_or("1.dp");
                    cd_args.push(format!("border = BorderStroke({bw}, {bc})"));
                }
                out.push_str(&format!("{pad}Card({}) {{\n", cd_args.join(", ")));
                let inner_indent = if let Some(ref p) = resolved_padding {
                    let pad_expr = ov_patch
                        .as_deref()
                        .map(|ovp| format!("{ovp}.resolvedPadding({p})"))
                        .unwrap_or_else(|| p.clone());
                    if let Some(ref gap) = resolved_gap {
                        out.push_str(&format!(
                            "{pad}    Column(modifier = Modifier.padding({pad_expr}), verticalArrangement = Arrangement.spacedBy({gap})) {{\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "{pad}    Column(modifier = Modifier.padding({pad_expr})) {{\n"
                        ));
                    }
                    indent + 2
                } else {
                    indent + 1
                };
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        inner_indent,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                if resolved_padding.is_some() {
                    out.push_str(&format!("{pad}    }}\n"));
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "TopAppBar" | "CenterAlignedTopAppBar" => {
                let m3_name = el.tag.as_str();
                self.require_import(format!("androidx.compose.material3.{m3_name}"));
                let title_expr = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "title" || k == "label")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let mut bar_args = Vec::new();
                if let Some(t) = title_expr {
                    bar_args.push(format!("title = {{ Text(text = {t}) }}"));
                } else {
                    bar_args.push("title = {}".to_string());
                }
                bar_args.push(format!("modifier = {mod_chain}"));
                if resolved_bg.is_some() || resolved_fg.is_some() {
                    self.require_import("androidx.compose.material3.TopAppBarDefaults");
                    let mut cargs = Vec::new();
                    if let Some(ref bg) = resolved_bg {
                        cargs.push(format!("containerColor = {bg}"));
                    }
                    if let Some(ref fg) = resolved_fg {
                        cargs.push(format!("titleContentColor = {fg}"));
                    }
                    bar_args.push(format!(
                        "colors = TopAppBarDefaults.topAppBarColors({})",
                        cargs.join(", ")
                    ));
                }
                if el.children.is_empty() {
                    out.push_str(&format!("{pad}{m3_name}({})\n", bar_args.join(", ")));
                } else {
                    out.push_str(&format!("{pad}{m3_name}(\n{pad}    title = {{\n"));
                    for c in &el.children {
                        self.emit_child(
                            file,
                            comp,
                            c,
                            indent + 2,
                            &merged_typo,
                            override_surface,
                            motion_plan,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}    }},\n{pad}    modifier = {mod_chain},\n"));
                    if resolved_bg.is_some() || resolved_fg.is_some() {
                        let mut cargs = Vec::new();
                        if let Some(ref bg) = resolved_bg {
                            cargs.push(format!("containerColor = {bg}"));
                        }
                        if let Some(ref fg) = resolved_fg {
                            cargs.push(format!("titleContentColor = {fg}"));
                        }
                        out.push_str(&format!(
                            "{pad}    colors = TopAppBarDefaults.topAppBarColors({}),\n",
                            cargs.join(", ")
                        ));
                    }
                    out.push_str(&format!("{pad})\n"));
                }
                return true;
            }
            "NavigationBar" => {
                self.require_import("androidx.compose.material3.NavigationBar");
                let mut nb_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref bg) = resolved_bg {
                    nb_args.push(format!("containerColor = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    nb_args.push(format!("contentColor = {fg}"));
                }
                out.push_str(&format!("{pad}NavigationBar({}) {{\n", nb_args.join(", ")));
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 1,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "NavigationBarItem" => {
                self.require_import("androidx.compose.material3.NavigationBarItem");
                let selected = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "selected")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "false".to_string());
                let on_click = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke() }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let chain = self.effective_target_chain();
                let icon_name = el
                    .args
                    .iter()
                    .find(|(k, _)| matches!(k.as_str(), "icon" | "material" | "symbol"))
                    .and_then(|(_, v)| resolve_material_icon_name(self.graph, file, v, &chain))
                    .unwrap_or_else(|| "Home".to_string());
                self.require_import("androidx.compose.material3.Icon");
                self.require_import("androidx.compose.material.icons.Icons");
                self.require_import(format!("androidx.compose.material.icons.rounded.{icon_name}"));
                let lbl = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.kotlin_prop_or_expr(file, comp, v, None));
                let mut item_args = vec![
                    format!("selected = {selected}"),
                    format!("onClick = {on_click}"),
                    format!(
                        "icon = {{ Icon(imageVector = Icons.Rounded.{icon_name}, contentDescription = null) }}"
                    ),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(l) = lbl {
                    item_args.push(format!("label = {{ Text(text = {l}) }}"));
                }
                out.push_str(&format!("{pad}NavigationBarItem({})\n", item_args.join(", ")));
                return true;
            }
            "ModalBottomSheet" => {
                self.require_import("androidx.compose.material3.ModalBottomSheet");
                let on_dismiss = self
                    .current_interactions
                    .borrow()
                    .element_primary
                    .get(&el.id)
                    .map(|cb| format!("{{ {cb}?.invoke() }}"))
                    .unwrap_or_else(|| "{}".to_string());
                let mut sheet_args = vec![
                    format!("onDismissRequest = {on_dismiss}"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(ref r) = resolved_radius {
                    sheet_args.push(format!("shape = RoundedCornerShape({r})"));
                }
                if let Some(ref bg) = resolved_bg {
                    sheet_args.push(format!("containerColor = {bg}"));
                }
                out.push_str(&format!(
                    "{pad}ModalBottomSheet({}) {{\n",
                    sheet_args.join(", ")
                ));
                for c in &el.children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 1,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "Scaffold" => {
                self.require_import("androidx.compose.material3.Scaffold");
                let mut top_bar_el: Option<&ElementNode> = None;
                let mut bottom_bar_el: Option<&ElementNode> = None;
                let mut body_children: Vec<&ChildNode> = Vec::new();
                for c in &el.children {
                    match c {
                        ChildNode::Element(sub)
                            if matches!(sub.tag.as_str(), "TopAppBar" | "CenterAlignedTopAppBar")
                                && top_bar_el.is_none() =>
                        {
                            top_bar_el = Some(sub);
                        }
                        ChildNode::Element(sub)
                            if sub.tag == "NavigationBar" && bottom_bar_el.is_none() =>
                        {
                            bottom_bar_el = Some(sub);
                        }
                        other => body_children.push(other),
                    }
                }
                let mut sc_args = vec![format!("modifier = {mod_chain}")];
                if let Some(tb) = top_bar_el {
                    let mut tb_buf = String::new();
                    self.emit_element(
                        file,
                        comp,
                        tb,
                        indent + 2,
                        false,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        &mut tb_buf,
                    );
                    sc_args.push(format!("topBar = {{\n{tb_buf}{pad}    }}"));
                }
                if let Some(bb) = bottom_bar_el {
                    let mut bb_buf = String::new();
                    self.emit_element(
                        file,
                        comp,
                        bb,
                        indent + 2,
                        false,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        &mut bb_buf,
                    );
                    sc_args.push(format!("bottomBar = {{\n{bb_buf}{pad}    }}"));
                }
                if let Some(ref bg) = resolved_bg {
                    sc_args.push(format!("containerColor = {bg}"));
                }
                if let Some(ref fg) = resolved_fg {
                    sc_args.push(format!("contentColor = {fg}"));
                }
                out.push_str(&format!(
                    "{pad}Scaffold({}) {{ innerPadding ->\n{pad}    Box(modifier = Modifier.padding(innerPadding)) {{\n",
                    sc_args.join(", ")
                ));
                for c in body_children {
                    self.emit_child(
                        file,
                        comp,
                        c,
                        indent + 2,
                        &merged_typo,
                        override_surface,
                        motion_plan,
                        this_override_field,
                        out,
                    );
                }
                out.push_str(&format!("{pad}    }}\n{pad}}}\n"));
                return true;
            }
            "LazyColumn" => {
                self.require_import("androidx.compose.foundation.lazy.LazyColumn");
                let mut lc_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref p) = resolved_padding {
                    lc_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lc_args.push(format!("verticalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyColumn({}) {{\n", lc_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "LazyRow" => {
                self.require_import("androidx.compose.foundation.lazy.LazyRow");
                let mut lr_args = vec![format!("modifier = {mod_chain}")];
                if let Some(ref p) = resolved_padding {
                    lr_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lr_args.push(format!("horizontalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyRow({}) {{\n", lr_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "LazyVerticalGrid" => {
                self.require_import("androidx.compose.foundation.lazy.grid.GridCells");
                self.require_import("androidx.compose.foundation.lazy.grid.LazyVerticalGrid");
                let cols = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "columns")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let mut lg_args = vec![
                    format!("columns = GridCells.Fixed({cols})"),
                    format!("modifier = {mod_chain}"),
                ];
                if let Some(ref p) = resolved_padding {
                    lg_args.push(format!("contentPadding = {p}"));
                }
                if let Some(ref gap) = resolved_gap {
                    lg_args.push(format!("verticalArrangement = Arrangement.spacedBy({gap})"));
                    lg_args.push(format!("horizontalArrangement = Arrangement.spacedBy({gap})"));
                }
                out.push_str(&format!("{pad}LazyVerticalGrid({}) {{\n", lg_args.join(", ")));
                self.emit_lazy_children(
                    file,
                    comp,
                    &el.children,
                    indent,
                    &pad,
                    &merged_typo,
                    override_surface,
                    motion_plan,
                    this_override_field,
                    out,
                );
                out.push_str(&format!("{pad}}}\n"));
                return true;
            }
            "Text" => {
                // Direct `Text(...)` emission with zero redundant wrapper `Column`.
                let direct_text = match el.children.as_slice() {
                    [ChildNode::Text { id, value, styles, .. }] => {
                        Some((id.as_str(), value.clone(), styles.as_slice()))
                    }
                    [] => el
                        .args
                        .iter()
                        .find(|(k, _)| k == "text" || k == "label")
                        .map(|(_, v)| (el.id.as_str(), v.clone(), &[][..])),
                    _ => None,
                };
                if let Some((text_id, value, extra_styles)) = direct_text {
                    let mod_opt = if mod_chain != "Modifier" {
                        Some(mod_chain.as_str())
                    } else {
                        None
                    };
                    self.emit_text_composable(
                        file,
                        comp,
                        text_id,
                        &value,
                        extra_styles,
                        indent,
                        &merged_typo,
                        this_override_field,
                        mod_opt,
                        out,
                    );
                    return true;
                }
            }
            _ => {}
        }
        false
    }
}
