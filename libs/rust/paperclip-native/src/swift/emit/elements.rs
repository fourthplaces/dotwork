use super::super::*;
use super::*;

impl<'a> SwiftCtx<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::swift) fn emit_element_view(
        &self,
        file: &str,
        comp: &ComponentDecl,
        el: &ElementNode,
        indent: usize,
        prop_types: &BTreeMap<String, (Option<TypeExpr>, String)>,
        override_surface: &SwiftOverrideSurface,
        out: &mut String,
    ) {
        let pad = "    ".repeat(indent);

        // Component instantiation (`SmartCard(...)` or cross-target `DotworkView` mount)?
        if let Some((target_file, target_comp)) =
            self.graph
                .resolve_component(file, el.namespace.as_deref(), &el.tag)
        {
            // Cross-target engine mount (`platform-adapter` native binding OR `portable-gpu` Metal `DotworkView`)
            if let Some(target_doc) = self.graph.documents.get(&target_file) {
                let child_target = target_doc.effective_target();
                if !matches!(child_target, "any" | "swiftui" | "html" | "compose") {
                    if let Some(binding) = self.options.platform_bindings.get(child_target) {
                        if let Some(ref imp) = binding.import {
                            self.require_swift_import(imp);
                        }
                        let view_name = binding
                            .view
                            .as_deref()
                            .filter(|v| crate::is_valid_native_type_ident(v))
                            .map(|v| v.trim().to_string())
                            .unwrap_or_else(|| sanitize_swift_type_name(&target_comp.name));
                        let mut raw_args: Vec<(String, String)> = Vec::new();
                        if let Some(asset_arg) = binding
                            .asset_arg
                            .as_deref()
                            .filter(|a| crate::is_valid_native_type_ident(a))
                        {
                            let explicit_asset = el.args.iter().any(|(k, _)| k == asset_arg);
                            if !explicit_asset {
                                let bundle_stem = std::path::Path::new(&target_file)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(&target_comp.name);
                                let safe_stem = escape_swift_str(bundle_stem);
                                raw_args.push((
                                    asset_arg.to_string(),
                                    format!("\"{safe_stem}\""),
                                ));
                            }
                        }
                        for (k, v) in &el.args {
                            if matches!(k.as_str(), "id" | "class" | "className" | "mode") {
                                continue;
                            }
                            let val = self.swift_prop_or_expr(file, comp, v, None);
                            raw_args.push((k.clone(), val));
                        }
                        let mut bind_args = Vec::with_capacity(raw_args.len());
                        if !binding.arg_order.is_empty() {
                            let mut used = vec![false; raw_args.len()];
                            for ordered_key in &binding.arg_order {
                                for (idx, (k, val)) in raw_args.iter().enumerate() {
                                    if !used[idx] && k == ordered_key {
                                        bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                                        used[idx] = true;
                                    }
                                }
                            }
                            for (idx, (k, val)) in raw_args.iter().enumerate() {
                                if !used[idx] {
                                    bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                                }
                            }
                        } else {
                            for (k, val) in &raw_args {
                                bind_args.push(format!("{}: {val}", escape_swift_ident(k)));
                            }
                        }
                        if el.children.is_empty() {
                            out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                        } else {
                            out.push_str(&format!(
                                "{pad}{view_name}({}) {{\n",
                                bind_args.join(", ")
                            ));
                            for c in &el.children {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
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
                        return;
                    }
                    self.uses_dotwork_view.set(true);
                    let bundle_stem = std::path::Path::new(&target_file)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&target_comp.name);
                    let safe_stem = escape_swift_str(bundle_stem);
                    out.push_str(&format!("{pad}DotworkView(\"{safe_stem}\")"));
                    for (k, v) in &el.args {
                        if matches!(k.as_str(), "id" | "class" | "className" | "mode") {
                            continue;
                        }
                        let safe_k = escape_swift_str(k);
                        match k.as_str() {
                            "playing" => {
                                let p_expr = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.playing({p_expr})"));
                            }
                            "calm" => {
                                let c_expr = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.calm({c_expr})"));
                            }
                            "scene" => {
                                let sc = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.scene({sc})"));
                            }
                            "fallback" => {
                                let fb = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.fallback({fb})"));
                            }
                            "storyboard" => {
                                let dv = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.driver(\"storyboard\", {dv})"));
                            }
                            other if other.ends_with("Role") && other.len() > 4 => {
                                let role_name = escape_swift_str(&other[..other.len() - 4]);
                                let color_or_hex = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.role(\"{role_name}\", {color_or_hex})"));
                            }
                            other
                                if other.starts_with("driver")
                                    && other.len() > 6
                                    && other.as_bytes()[6].is_ascii_uppercase() =>
                            {
                                let rest = &other[6..];
                                let mut chars = rest.chars();
                                let driver_name = match chars.next() {
                                    Some(first) => format!("{}{}", first.to_ascii_lowercase(), chars.as_str()),
                                    None => rest.to_string(),
                                };
                                let safe_driver = escape_swift_str(&driver_name);
                                let dv = self.swift_prop_or_expr(file, comp, v, None);
                                out.push_str(&format!("\n{pad}.driver(\"{safe_driver}\", {dv})"));
                            }
                            _ => match v {
                                Expr::Bool(b) => {
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {b})"));
                                }
                                Expr::Number(n) => {
                                    let num_s = if n.fract() == 0.0 {
                                        format!("{n:.1}")
                                    } else {
                                        format!("{n}")
                                    };
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {num_s})"));
                                }
                                Expr::Str(s) => {
                                    let safe_v = escape_swift_str(s);
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", \"{safe_v}\")"));
                                }
                                other => {
                                    let val = self.swift_prop_or_expr(file, comp, other, None);
                                    out.push_str(&format!("\n{pad}.param(\"{safe_k}\", {val})"));
                                }
                            },
                        }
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
                    return;
                }
            }
            if target_comp.render.is_none() {
                if let Some(sc) = self.extract_swift_script(&target_file, target_comp) {
                    for imp in &sc.imports {
                        self.require_swift_import(imp);
                    }
                    let view_name = sc
                        .controller
                        .as_deref()
                        .filter(|v| crate::is_valid_native_type_ident(v))
                        .map(|v| v.trim().to_string())
                        .unwrap_or_else(|| sanitize_swift_type_name(&target_comp.name));
                    let target_prop_order: Vec<(String, Option<TypeExpr>)> = target_comp
                        .all_props()
                        .into_iter()
                        .filter(|(_, p)| match p.type_expr.as_ref() {
                            Some(TypeExpr::Primitive {
                                primitive: PrimitiveType::Slot,
                            }) => false,
                            Some(TypeExpr::Optional { inner }) => !matches!(
                                inner.as_ref(),
                                TypeExpr::Primitive {
                                    primitive: PrimitiveType::Slot
                                }
                            ),
                            _ => true,
                        })
                        .map(|(_, p)| (p.name.clone(), p.type_expr.clone()))
                        .collect();
                    let mut bind_args: Vec<String> = Vec::new();
                    let mut used_arg_keys = BTreeSet::new();
                    for (pname, pty) in &target_prop_order {
                        if let Some((_, v)) = el.args.iter().find(|(k, _)| k == pname) {
                            let arg_val = self.swift_prop_or_expr(file, comp, v, pty.as_ref());
                            bind_args.push(format!("{}: {arg_val}", escape_swift_ident(pname)));
                            used_arg_keys.insert(pname.clone());
                        }
                    }
                    for (k, v) in &el.args {
                        if used_arg_keys.contains(k)
                            || matches!(k.as_str(), "id" | "class" | "className" | "mode")
                        {
                            continue;
                        }
                        let arg_val = self.swift_prop_or_expr(file, comp, v, None);
                        bind_args.push(format!("{}: {arg_val}", escape_swift_ident(k)));
                    }

                    let mut named_slots: Vec<(String, Vec<&ChildNode>)> = Vec::new();
                    let mut default_children: Vec<&ChildNode> = Vec::new();
                    for c in &el.children {
                        match c {
                            ChildNode::Insert { name, children, .. } => {
                                if name == "children" || name == "content" {
                                    default_children.extend(children.iter());
                                } else {
                                    named_slots.push((name.clone(), children.iter().collect()));
                                }
                            }
                            other => default_children.push(other),
                        }
                    }

                    if default_children.is_empty() && named_slots.is_empty() {
                        out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                    } else {
                        out.push_str(&format!("{pad}{view_name}({})", bind_args.join(", ")));
                        if !default_children.is_empty() {
                            out.push_str(" {\n");
                            for c in default_children {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
                        }
                        for (idx, (sname, schildren)) in named_slots.into_iter().enumerate() {
                            if idx == 0 && !out.ends_with('}') {
                                out.push_str(" {\n");
                            } else {
                                out.push_str(&format!(" {}: {{\n", escape_swift_ident(&sname)));
                            }
                            for c in schildren {
                                self.emit_child_view(
                                    file,
                                    comp,
                                    c,
                                    indent + 1,
                                    prop_types,
                                    override_surface,
                                    None,
                                    out,
                                );
                            }
                            out.push_str(&format!("{pad}}}"));
                        }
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
                    return;
                }
            }
            let target_name = sanitize_swift_type_name(&target_comp.name);
            let target_props: BTreeMap<String, Option<TypeExpr>> = target_comp
                .all_props()
                .into_iter()
                .map(|(_, p)| (p.name.clone(), p.type_expr.clone()))
                .collect();
            let mut call_args: Vec<String> = Vec::new();
            for (k, v) in &el.args {
                if let Some(pty) = target_props.get(k) {
                    let arg_val = self.swift_prop_or_expr(file, comp, v, pty.as_ref());
                    call_args.push(format!("{}: {arg_val}", escape_swift_ident(k)));
                } else if let Some(vd) = target_comp.variants.iter().find(|vd| match &vd.kind {
                    VariantKind::Boolean { name, .. } => name == k,
                    VariantKind::Exclusive { group, .. } => group == k,
                }) {
                    match &vd.kind {
                        VariantKind::Boolean { .. } => {
                            let forwarded_ident = match v {
                                Expr::Keyword(name)
                                    if comp.all_props().iter().any(|(_, p)| p.name == *name)
                                        || comp.variants.iter().any(|pv| {
                                            matches!(&pv.kind, VariantKind::Boolean { name: vn, .. } if vn == name)
                                        }) =>
                                {
                                    Some(escape_swift_ident(name))
                                }
                                Expr::Reference(r)
                                    if r.segments.len() == 1
                                        && (comp
                                            .all_props()
                                            .iter()
                                            .any(|(_, p)| p.name == r.segments[0])
                                            || comp.variants.iter().any(|pv| {
                                                matches!(&pv.kind, VariantKind::Boolean { name: vn, .. } if vn == &r.segments[0])
                                            })) =>
                                {
                                    Some(escape_swift_ident(&r.segments[0]))
                                }
                                _ => None,
                            };
                            if let Some(ident) = forwarded_ident {
                                call_args.push(format!("{}: {ident}", escape_swift_ident(k)));
                            } else {
                                let b = match v {
                                    Expr::Bool(b) => *b,
                                    _ => true,
                                };
                                call_args.push(format!("{}: {b}", escape_swift_ident(k)));
                            }
                        }
                        VariantKind::Exclusive { .. } => {
                            if let Some(s) = v.as_str_like() {
                                call_args.push(format!(
                                    "{}: .{}",
                                    escape_swift_ident(k),
                                    swift_case_ident(s)
                                ));
                            }
                        }
                    }
                }
            }
            if let Some(fwds) = self
                .current_interactions
                .borrow()
                .forwarded_calls
                .get(&el.id)
                .cloned()
            {
                for (child_param, parent_param) in fwds {
                    call_args.push(format!("{child_param}: {parent_param}"));
                }
            }
            let target_surface = self.build_override_surface(&target_file, target_comp);
            if !target_surface.is_empty() {
                let resolved_ov = paperclip::resolve_instance_overrides(
                    self.graph,
                    &target_file,
                    target_comp,
                    &el.overrides,
                );
                let static_ov = if !resolved_ov.is_empty() {
                    self.swift_overrides_expr(
                        file,
                        &target_file,
                        target_comp,
                        &resolved_ov,
                        prop_types,
                    )
                } else {
                    None
                };
                let forwarded_field = override_surface
                    .component_parts
                    .get(&el.id)
                    .map(|(f, _)| escape_swift_ident(f));
                match (static_ov, forwarded_field) {
                    (Some(st), Some(fwd)) => {
                        call_args.push(format!("overrides: ({st}).merged(with: overrides.{fwd})"));
                    }
                    (Some(st), None) => {
                        call_args.push(format!("overrides: {st}"));
                    }
                    (None, Some(fwd)) => {
                        call_args.push(format!("overrides: overrides.{fwd} ?? .init()"));
                    }
                    (None, None) => {}
                }
            }
            out.push_str(&format!("{pad}{target_name}({})", call_args.join(", ")));
            self.emit_node_tracking(file, &el.id, true, indent, out);
            out.push('\n');
            return;
        }

        if self.emit_native_leaf_element(
            file,
            comp,
            el,
            indent,
            prop_types,
            override_surface,
            out,
        ) {
            return;
        }

        // Check if this element switches on a discriminated union prop via derived variant styles!
        let this_override_field = override_surface.element_parts.get(&el.id).map(String::as_str);
        if let Some((union_prop, disc_info)) = self.find_union_switch_for_element(file, comp, el) {
            let prop_ident = escape_swift_ident(&union_prop);
            out.push_str(&format!("{pad}switch {prop_ident} {{\n"));
            for (tag, _, _) in &disc_info.branches {
                let case_name = swift_case_ident(tag);
                out.push_str(&format!("{pad}case .{case_name}(let _{prop_ident}):\n"));
                let is_grid = tag == "grid";
                if is_grid {
                    out.push_str(&format!(
                        "{pad}    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: _{prop_ident}.gap), count: max(1, _{prop_ident}.columns)), spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 2,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}    }}\n"));
                } else {
                    out.push_str(&format!(
                        "{pad}    Group {{\n{pad}        if _{prop_ident}.direction == .row {{\n{pad}            HStack(spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 4,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!(
                        "{pad}            }}\n{pad}        }} else {{\n{pad}            VStack(alignment: .leading, spacing: _{prop_ident}.gap) {{\n"
                    ));
                    for c in &el.children {
                        self.emit_child_view(
                            file,
                            comp,
                            c,
                            indent + 4,
                            prop_types,
                            override_surface,
                            this_override_field,
                            out,
                        );
                    }
                    out.push_str(&format!("{pad}            }}\n{pad}        }}\n{pad}    }}\n"));
                }
            }
            out.push_str(&format!("{pad}}}\n"));
            return;
        }

        // Determine container view from style `display` + `flexDirection` (or native SwiftUI tag)
        let base_decls = self.collect_flattened_base_decls(file, el);
        let mut is_passthrough_view = false;
        let container = match el.tag.as_str() {
            "VStack"
            | "HStack"
            | "ZStack"
            | "LazyVStack"
            | "LazyHStack"
            | "LazyVGrid"
            | "LazyHGrid"
            | "Group"
            | "ScrollView"
            | "NavigationStack"
            | "NavigationSplitView"
            | "NavigationLink"
            | "TabView"
            | "List"
            | "Section"
            | "Form"
            | "Grid"
            | "GridRow"
            | "DisclosureGroup"
            | "ViewThatFits" => el.tag.as_str(),
            _ => {
                let is_strict = self.options.strict_native
                    || self
                        .graph
                        .documents
                        .get(file)
                        .is_some_and(|d| d.effective_target() == "swiftui");
                let is_raw_html_tag = matches!(
                    el.tag.as_str(),
                    "div"
                        | "span"
                        | "p"
                        | "article"
                        | "section"
                        | "header"
                        | "footer"
                        | "main"
                        | "nav"
                        | "aside"
                        | "button"
                        | "input"
                        | "textarea"
                        | "select"
                        | "a"
                        | "img"
                        | "ul"
                        | "ol"
                        | "li"
                        | "table"
                        | "form"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                );
                if is_strict && is_raw_html_tag {
                    self.strict_errors.borrow_mut().push(format!(
                        "{}:{}: Raw HTML element `<{}>` cannot be silently translated into fake native SwiftUI inside `{}` (zero fake-native fallback policy). Author a native SwiftUI view (`VStack`, `HStack`, `Button`, `List`, etc.) or implement a shared Layer 2 `contract`.",
                        file, el.span.line, el.tag, comp.name
                    ));
                    return;
                }
                // Pass through PascalCase SwiftUI / companion views (`DatePicker`, `Chart`, `Map`,
                // custom `PencilCanvas`) instead of silently downgrading them to `VStack`.
                if el.tag != "Text"
                    && el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                {
                    is_passthrough_view = true;
                    el.tag.as_str()
                } else {
                    let disp = base_decls
                        .get("display")
                        .and_then(|e| e.as_str_like())
                        .unwrap_or("block");
                    let dir = base_decls
                        .get("flexDirection")
                        .or_else(|| base_decls.get("flex-direction"))
                        .and_then(|e| e.as_str_like())
                        .unwrap_or("column");
                    if disp == "flex" && dir == "row" {
                        "HStack"
                    } else {
                        "VStack"
                    }
                }
            }
        };

        let spacing_arg = base_decls.get("gap").map(|g| {
            format!(
                "spacing: {}",
                self.swift_expr_for_type(
                    file,
                    g,
                    Some(&TypeExpr::Primitive {
                        primitive: PrimitiveType::Length
                    })
                )
            )
        });

        let header = match (container, spacing_arg) {
            ("HStack", Some(sp)) => format!("HStack(alignment: .center, {sp})"),
            ("HStack", None) => "HStack(alignment: .center)".to_string(),
            ("VStack", Some(sp)) => format!("VStack(alignment: .leading, {sp})"),
            ("VStack", None) => "VStack(alignment: .leading)".to_string(),
            ("LazyHStack", Some(sp)) => format!("LazyHStack(alignment: .center, {sp})"),
            ("LazyHStack", None) => "LazyHStack(alignment: .center)".to_string(),
            ("LazyVStack", Some(sp)) => format!("LazyVStack(alignment: .leading, {sp})"),
            ("LazyVStack", None) => "LazyVStack(alignment: .leading)".to_string(),
            ("LazyVGrid", sp) => {
                let cols = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "columns")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let sp_s = sp.unwrap_or_else(|| "spacing: 12".to_string());
                format!("LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: {cols}), {sp_s})")
            }
            ("LazyHGrid", sp) => {
                let rows = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "rows")
                    .and_then(|(_, v)| v.as_f64())
                    .map(|n| (n.round() as usize).max(1))
                    .unwrap_or(2);
                let sp_s = sp.unwrap_or_else(|| "spacing: 12".to_string());
                format!("LazyHGrid(rows: Array(repeating: GridItem(.flexible()), count: {rows}), {sp_s})")
            }
            ("Section", _) => {
                if let Some((_, hdr)) = el.args.iter().find(|(k, _)| k == "header") {
                    let h_s = self.swift_prop_or_expr(file, comp, hdr, None);
                    format!("Section({h_s})")
                } else {
                    "Section".to_string()
                }
            }
            ("NavigationLink", _) => {
                let lbl = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "label" || k == "title")
                    .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                    .unwrap_or_else(|| "\"Open\"".to_string());
                format!("NavigationLink({lbl})")
            }
            ("ScrollView", _) => {
                let horiz = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "axis" || k == "axes")
                    .and_then(|(_, v)| v.as_str_like())
                    .is_some_and(|s| s.eq_ignore_ascii_case("horizontal"));
                let indicators = el
                    .args
                    .iter()
                    .find(|(k, _)| k == "showsIndicators")
                    .map(|(_, v)| matches!(v, Expr::Bool(true)))
                    .unwrap_or(false);
                if horiz {
                    format!("ScrollView(.horizontal, showsIndicators: {indicators})")
                } else {
                    format!("ScrollView(.vertical, showsIndicators: {indicators})")
                }
            }
            (other, _) => {
                if is_passthrough_view {
                    let passthrough_args: Vec<String> = el
                        .args
                        .iter()
                        .filter(|(k, _)| {
                            !matches!(
                                k.as_str(),
                                "id"
                                    | "class"
                                    | "className"
                                    | "mode"
                                    | "navigationTitle"
                                    | "navigationBarTitleDisplayMode"
                                    | "titleDisplayMode"
                                    | "tabTitle"
                                    | "tabIcon"
                                    | "scrollDismissesKeyboard"
                                    | "tag"
                            )
                        })
                        .map(|(k, v)| {
                            let val = self.swift_prop_or_expr(file, comp, v, None);
                            format!("{}: {val}", escape_swift_ident(k))
                        })
                        .collect();
                    if passthrough_args.is_empty() {
                        format!("{other}()")
                    } else {
                        format!("{other}({})", passthrough_args.join(", "))
                    }
                } else {
                    other.to_string()
                }
            }
        };

        if is_passthrough_view && el.children.is_empty() {
            out.push_str(&format!("{pad}{header}"));
        } else {
            out.push_str(&format!("{pad}{header} {{\n"));
            if el.children.is_empty() {
                out.push_str(&format!("{pad}    EmptyView()\n"));
            } else {
                for c in &el.children {
                    self.emit_child_view(
                        file,
                        comp,
                        c,
                        indent + 1,
                        prop_types,
                        override_surface,
                        this_override_field,
                        out,
                    );
                }
            }
            out.push_str(&format!("{pad}}}"));
        }

        // Native iOS chrome modifiers from element args (guarded with `#if os(iOS)` where UIKit-only)
        if let Some((_, title_v)) = el.args.iter().find(|(k, _)| k == "navigationTitle") {
            let t_s = self.swift_prop_or_expr(file, comp, title_v, None);
            out.push_str(&format!("\n{pad}.navigationTitle({t_s})"));
        }
        if let Some((_, mode_v)) = el
            .args
            .iter()
            .find(|(k, _)| k == "navigationBarTitleDisplayMode" || k == "titleDisplayMode")
        {
            if let Some(m) = mode_v.as_str_like() {
                let m_case = match m.trim() {
                    "inline" => ".inline",
                    "automatic" => ".automatic",
                    _ => ".large",
                };
                out.push_str(&format!(
                    "\n{pad}#if os(iOS)\n{pad}.navigationBarTitleDisplayMode({m_case})\n{pad}#endif"
                ));
            }
        }
        if container == "List" {
            if let Some((_, ls_v)) = el.args.iter().find(|(k, _)| k == "listStyle") {
                if let Some(s) = ls_v.as_str_like() {
                    match s.trim() {
                        "insetGrouped" => {
                            out.push_str(&format!(
                                "\n{pad}#if os(iOS)\n{pad}.listStyle(.insetGrouped)\n{pad}#endif"
                            ));
                        }
                        "plain" => {
                            out.push_str(&format!("\n{pad}.listStyle(.plain)"));
                        }
                        "inset" => {
                            out.push_str(&format!("\n{pad}.listStyle(.inset)"));
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some((_, tt_v)) = el.args.iter().find(|(k, _)| k == "tabTitle") {
            let tt_s = self.swift_prop_or_expr(file, comp, tt_v, None);
            let ti_s = el
                .args
                .iter()
                .find(|(k, _)| k == "tabIcon")
                .map(|(_, v)| self.swift_prop_or_expr(file, comp, v, None))
                .unwrap_or_else(|| "\"circle\"".to_string());
            out.push_str(&format!(
                "\n{pad}.tabItem {{ Label({tt_s}, systemImage: {ti_s}) }}"
            ));
        }
        if let Some((_, kb_v)) = el.args.iter().find(|(k, _)| k == "scrollDismissesKeyboard") {
            if let Some(mode) = kb_v.as_str_like() {
                let m = match mode.trim() {
                    "immediately" => ".immediately",
                    "never" => ".never",
                    _ => ".interactively",
                };
                out.push_str(&format!(
                    "\n{pad}#if os(iOS)\n{pad}.scrollDismissesKeyboard({m})\n{pad}#endif"
                ));
            }
        }
        if let Some((_, tag_v)) = el.args.iter().find(|(k, _)| k == "tag") {
            let tg = self.swift_prop_or_expr(file, comp, tag_v, None);
            out.push_str(&format!("\n{pad}.tag({tg})"));
        }

        if !el.signals.is_empty() {
            let sig_presses: Vec<String> = el
                .signals
                .iter()
                .filter(|s| matches!(s.event.as_str(), "press" | "click"))
                .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                .collect();
            let sig_submits: Vec<String> = el
                .signals
                .iter()
                .filter(|s| matches!(s.event.as_str(), "submit" | "commit"))
                .map(|s| format!("on{}?()", sanitize_swift_type_name(&s.target)))
                .collect();
            let mut sig_disabled = Vec::new();
            for s in &el.signals {
                let name = format!("{}Disabled", escape_swift_ident(&s.target));
                if !sig_disabled.contains(&name) {
                    sig_disabled.push(name);
                }
            }
            if !sig_presses.is_empty() {
                out.push_str(&format!("\n{pad}.onTapGesture {{ {} }}", sig_presses.join("; ")));
            }
            if !sig_submits.is_empty() {
                out.push_str(&format!("\n{pad}.onSubmit {{ {} }}", sig_submits.join("; ")));
            }
            if !sig_disabled.is_empty() {
                out.push_str(&format!("\n{pad}.disabled({})", sig_disabled.join(" || ")));
            }
        }

        // Emit core SwiftUI modifiers from base styles + optional border variant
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
    }
}
