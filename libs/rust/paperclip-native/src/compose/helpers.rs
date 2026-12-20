use super::*;

pub(super) struct ComposeSlotSpec {
    pub(super) param_name: String,
}

pub(super) fn compose_slot_param_name(slot_name: &str, multi_slot: bool) -> String {
    if !multi_slot || slot_name.is_empty() || slot_name == "children" {
        "content".to_string()
    } else {
        kt_camel_ident(slot_name)
    }
}

pub(super) fn collect_compose_slot_specs(render: &ElementNode) -> Vec<ComposeSlotSpec> {
    let raw = collect_element_slots(render);
    let unique_names: BTreeSet<&str> = raw.iter().map(|s| s.name).collect();
    let multi_slot = unique_names.len() > 1;
    let mut seen = BTreeSet::new();
    let mut named = Vec::new();
    let mut default_slot = None;
    for s in raw {
        let param = compose_slot_param_name(s.name, multi_slot);
        if !seen.insert(param.clone()) {
            continue;
        }
        if param == "content" {
            default_slot = Some(ComposeSlotSpec { param_name: param });
        } else {
            named.push(ComposeSlotSpec { param_name: param });
        }
    }
    if let Some(def) = default_slot {
        named.push(def);
    }
    named
}

pub(super) fn tree_uses_experimental_m3(el: &ElementNode) -> bool {
    if matches!(
        el.tag.as_str(),
        "TopAppBar" | "CenterAlignedTopAppBar" | "ModalBottomSheet"
    ) {
        return true;
    }
    el.children.iter().any(|c| match c {
        ChildNode::Element(child) => tree_uses_experimental_m3(child),
        ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
            children.iter().any(|sc| match sc {
                ChildNode::Element(e) => tree_uses_experimental_m3(e),
                _ => false,
            })
        }
        ChildNode::Text { .. } => false,
    })
}

pub(super) fn resolve_material_icon_name(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    target_chain: &[&str],
) -> Option<String> {
    let resolved = paperclip::resolve_select_expr(&graph.resolve_expr(file, expr), target_chain);
    let raw = match &resolved {
        Expr::FunctionCall { name, args } if name.eq_ignore_ascii_case("icon") => args
            .iter()
            .find(|a| matches!(a.name.as_deref(), Some("material" | "android")))
            .or_else(|| args.first())
            .and_then(|a| a.value.as_str_like())?,
        other => other.as_str_like()?,
    };
    Some(map_material_symbol_to_compose_icon(raw))
}

pub(super) fn map_material_symbol_to_compose_icon(raw: &str) -> String {
    let clean = raw
        .trim()
        .strip_prefix("material:")
        .or_else(|| raw.trim().strip_prefix("lucide:"))
        .unwrap_or(raw.trim());
    let norm = clean.to_ascii_lowercase().replace(['-', '.', ':'], "_");
    match norm.as_str() {
        "add" | "plus" => "Add".into(),
        "arrow_back" | "arrow_left" | "chevron_left" | "back" => "ArrowBack".into(),
        "arrow_forward" | "arrow_right" | "forward" => "ArrowForward".into(),
        "bookmark" | "bookmark_fill" => "Bookmark".into(),
        "check" | "checkmark" => "Check".into(),
        "check_circle" | "checkmark_circle" => "CheckCircle".into(),
        "close" | "xmark" => "Close".into(),
        "delete" | "trash" => "Delete".into(),
        "done" => "Done".into(),
        "edit" | "pencil" => "Edit".into(),
        "email" | "mail" | "envelope" => "Email".into(),
        "favorite" | "heart" => "Favorite".into(),
        "home" | "house" => "Home".into(),
        "info" | "info_circle" => "Info".into(),
        "chevron_right" | "keyboard_arrow_right" => "KeyboardArrowRight".into(),
        "list" => "List".into(),
        "lock" => "Lock".into(),
        "menu" => "Menu".into(),
        "more_vert" | "ellipsis" => "MoreVert".into(),
        "notifications" | "bell" => "Notifications".into(),
        "person" | "account_circle" => "Person".into(),
        "phone" => "Phone".into(),
        "place" | "location" | "mappin" => "Place".into(),
        "play" | "play_arrow" => "PlayArrow".into(),
        "refresh" => "Refresh".into(),
        "search" | "magnifyingglass" => "Search".into(),
        "send" | "paperplane" => "Send".into(),
        "settings" | "gear" | "gearshape" => "Settings".into(),
        "share" => "Share".into(),
        "shopping_cart" | "cart" => "ShoppingCart".into(),
        "star" | "star_fill" | "sparkles" => "Star".into(),
        "thumb_up" => "ThumbUp".into(),
        "warning" | "exclamationmark_triangle" => "Warning".into(),
        _ => {
            let p = pascal_case(&norm);
            if p.is_empty() {
                "Star".into()
            } else {
                p
            }
        }
    }
}

pub(super) fn universal_query_to_kotlin_expr(uq: &paperclip::UniversalQuery) -> String {
    match uq {
        paperclip::UniversalQuery::ViewportWidth { op, value_px } => {
            format!("(LocalConfiguration.current.screenWidthDp {op} {})", value_px.round() as i64)
        }
        paperclip::UniversalQuery::ViewportHeight { op, value_px } => {
            format!("(LocalConfiguration.current.screenHeightDp {op} {})", value_px.round() as i64)
        }
        paperclip::UniversalQuery::ViewportOrientation(o) => {
            if o == "landscape" {
                "(LocalConfiguration.current.screenWidthDp > LocalConfiguration.current.screenHeightDp)".to_string()
            } else {
                "(LocalConfiguration.current.screenHeightDp >= LocalConfiguration.current.screenWidthDp)".to_string()
            }
        }
        paperclip::UniversalQuery::ContainerWidth { op, value_px } => {
            format!("(maxWidth {op} {}.dp)", format_num(*value_px))
        }
        paperclip::UniversalQuery::ContainerHeight { op, value_px } => {
            format!("(maxHeight {op} {}.dp)", format_num(*value_px))
        }
        paperclip::UniversalQuery::SystemColorScheme(s) => {
            if s == "dark" {
                "isSystemInDarkTheme()".to_string()
            } else {
                "!isSystemInDarkTheme()".to_string()
            }
        }
        paperclip::UniversalQuery::SystemContrast(c) => {
            if c == "more" { "true".to_string() } else { "false".to_string() }
        }
        paperclip::UniversalQuery::SystemReducedMotion(r) => {
            if *r {
                "_pcReduceMotion".to_string()
            } else {
                "!_pcReduceMotion".to_string()
            }
        }
        paperclip::UniversalQuery::SystemReducedTransparency(r) => r.to_string(),
        paperclip::UniversalQuery::SystemDirection(d) => {
            if d == "rtl" {
                "(LocalLayoutDirection.current == LayoutDirection.Rtl)".to_string()
            } else {
                "(LocalLayoutDirection.current == LayoutDirection.Ltr)".to_string()
            }
        }
        paperclip::UniversalQuery::InputPointer(p) => (p == "coarse").to_string(),
        paperclip::UniversalQuery::InputHover(h) => h.to_string(),
    }
}

pub(super) fn is_compose_blend_driven_variant(comp: &ComponentDecl, v: &VariantDecl) -> bool {
    if comp.blends.is_empty() {
        return false;
    }
    let VariantKind::Boolean { name, triggers } = &v.kind else {
        return false;
    };
    if !triggers.is_empty() {
        return false;
    }
    let used_in_blend = comp
        .blends
        .iter()
        .any(|b| b.stops.iter().any(|s| s.state == *name));
    if !used_in_blend {
        return false;
    }
    // Keep manual if also explicitly referenced as a state transition endpoint
    let used_in_transition = comp
        .transitions
        .iter()
        .any(|tr| tr.from == *name || tr.to == *name);
    !used_in_transition
}

pub(super) fn compose_expr_to_seconds(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Measurement { value, unit } => match unit.as_str() {
            "ms" => Some(*value / 1000.0),
            "s" => Some(*value),
            _ => Some(*value),
        },
        Expr::Number(n) => Some(*n),
        _ => None,
    }
}

pub(super) fn compose_blend_stop_frac(expr: &Expr) -> f64 {
    match expr {
        Expr::Measurement { value, unit } if unit == "%" => (*value / 100.0).clamp(0.0, 1.0),
        Expr::Measurement { value, .. } => value.clamp(0.0, 1.0),
        Expr::Number(n) => n.clamp(0.0, 1.0),
        _ => 0.0,
    }
}

pub(super) fn parse_transform_into_compose_pose(expr: &Expr, pose: &mut ComposeStopPose) {
    match expr {
        Expr::FunctionCall { name, args } => match name.as_str() {
            "translateY" | "translatey" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_y = Some(v);
                }
            }
            "translateX" | "translatex" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_x = Some(v);
                }
            }
            "translate" => {
                if let Some(vx) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.offset_x = Some(vx);
                }
                if let Some(vy) = args.get(1).and_then(|a| a.value.as_f64()) {
                    pose.offset_y = Some(vy);
                }
            }
            "scale" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.scale = Some(v);
                }
            }
            "rotate" => {
                if let Some(v) = args.first().and_then(|a| a.value.as_f64()) {
                    pose.rotation = Some(v);
                }
            }
            _ => {}
        },
        Expr::List(items) | Expr::Spaced(items) => {
            for item in items {
                parse_transform_into_compose_pose(item, pose);
            }
        }
        _ => {}
    }
}

pub(super) fn compose_piecewise_lerp_expr(
    poses: &[(f64, ComposeStopPose)],
    default_val: f64,
    t_expr: &str,
    extract: impl Fn(&ComposeStopPose) -> Option<f64>,
) -> Option<String> {
    let any_set = poses.iter().any(|(_, p)| extract(p).is_some());
    if !any_set || poses.len() < 2 {
        return None;
    }
    let vals: Vec<(f64, f64)> = poses
        .iter()
        .map(|(f, p)| (*f, extract(p).unwrap_or(default_val)))
        .collect();
    if vals.windows(2).all(|w| (w[0].1 - w[1].1).abs() < 1e-6) {
        return None;
    }
    let mut expr = format!("{}f", format_num(vals.last().unwrap().1));
    for w in vals.windows(2).rev() {
        let (f0, v0) = w[0];
        let (f1, v1) = w[1];
        let span = (f1 - f0).max(1e-6);
        let seg_val = if (v0 - v1).abs() < 1e-6 {
            format!("{}f", format_num(v0))
        } else {
            let local_t = if f0.abs() < 1e-6 && (span - 1.0).abs() < 1e-6 {
                t_expr.to_string()
            } else if f0.abs() < 1e-6 {
                format!("(({t_expr}) / {}f).coerceIn(0f, 1f)", format_num(span))
            } else {
                format!(
                    "((({t_expr}) - {}f) / {}f).coerceIn(0f, 1f)",
                    format_num(f0),
                    format_num(span)
                )
            };
            format!("lerp({}f, {}f, {local_t})", format_num(v0), format_num(v1))
        };
        if (f1 - vals.last().unwrap().0).abs() < 1e-6 && vals.len() == 2 {
            return Some(seg_val);
        }
        expr = format!(
            "(if (({t_expr}) <= {}f) {seg_val} else {expr})",
            format_num(f1)
        );
    }
    Some(expr)
}

pub(super) fn kotlin_variant_combos_cond(comp: &ComponentDecl, combos: &[Vec<String>]) -> Option<String> {
    let comp_name = pascal_case(&comp.name);
    let or_parts: Vec<String> = combos
        .iter()
        .filter_map(|group| {
            let and_parts: Vec<String> = group
                .iter()
                .filter_map(|vname| {
                    for vd in &comp.variants {
                        if is_compose_blend_driven_variant(comp, vd) {
                            continue;
                        }
                        match &vd.kind {
                            VariantKind::Boolean { name, .. } if name == vname => {
                                return Some(name.clone());
                            }
                            VariantKind::Exclusive { group, states, .. }
                                if states.iter().any(|s| s == vname) =>
                            {
                                let enum_name = format!("{comp_name}{}", pascal_case(group));
                                let entry = vname.to_ascii_uppercase().replace('-', "_");
                                return Some(format!("{group} == {enum_name}.{entry}"));
                            }
                            _ => {}
                        }
                    }
                    None
                })
                .collect();
            if and_parts.len() == group.len() && !and_parts.is_empty() {
                Some(if and_parts.len() > 1 {
                    format!("({})", and_parts.join(" && "))
                } else {
                    and_parts[0].clone()
                })
            } else {
                None
            }
        })
        .collect();
    if or_parts.is_empty() {
        None
    } else if or_parts.len() == 1 {
        Some(or_parts[0].clone())
    } else {
        Some(format!("({})", or_parts.join(" || ")))
    }
}

pub(super) fn kotlin_tokens_obj_name(file: &str) -> String {
    let stem = file
        .rsplit('/')
        .next()
        .unwrap_or(file)
        .trim_end_matches(".pc");
    if stem.eq_ignore_ascii_case("tokens") {
        "ThemeTokens".to_string()
    } else {
        format!("{}Tokens", pascal_case(stem))
    }
}

pub(super) fn kotlin_font_weight(weight: u16) -> &'static str {
    match weight {
        0..=149 => "Thin",
        150..=249 => "ExtraLight",
        250..=349 => "Light",
        350..=449 => "Normal",
        450..=549 => "Medium",
        550..=649 => "SemiBold",
        650..=749 => "Bold",
        750..=849 => "ExtraBold",
        _ => "Black",
    }
}

pub(super) fn kt_camel_ident(s: &str) -> String {
    let parts: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let mut chars = part.chars();
            if let Some(c) = chars.next() {
                out.push(c.to_ascii_lowercase());
                out.push_str(chars.as_str());
            }
        } else {
            out.push_str(&pascal_case(part));
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ComposeStyleRouting {
    pub(super) routes_native_shape: bool,
    pub(super) routes_native_bg: bool,
    pub(super) routes_inner_padding: bool,
    pub(super) needs_fg_or_tint: bool,
    pub(super) needs_border: bool,
}

pub(super) struct ComposeElementStyles {
    pub(super) mod_chain: String,
    pub(super) ov_patch: Option<String>,
    pub(super) resolved_radius: Option<String>,
    pub(super) resolved_bg: Option<String>,
    pub(super) resolved_fg: Option<String>,
    pub(super) resolved_tint: Option<String>,
    pub(super) resolved_border_color: Option<String>,
    pub(super) resolved_border_width: Option<String>,
    pub(super) resolved_gap: Option<String>,
    pub(super) resolved_padding: Option<String>,
}

pub(super) fn is_valid_kotlin_import(imp: &str) -> bool {
    let trimmed = imp.trim();
    if trimmed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    let total = parts.len();
    parts.iter().enumerate().all(|(idx, seg)| {
        (idx + 1 == total && *seg == "*")
            || (!seg.is_empty()
                && seg
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    })
}

pub(super) fn compose_box_alignment(base: &BTreeMap<String, Expr>) -> Option<&'static str> {
    let align = base
        .get("alignItems")
        .or_else(|| base.get("align-items"))
        .and_then(|e| e.as_str_like());
    let justify = base
        .get("justifyContent")
        .or_else(|| base.get("justify-content"))
        .and_then(|e| e.as_str_like());
    match (align, justify) {
        (Some("center"), Some("center")) => Some("Alignment.Center"),
        (Some("center"), _) => Some("Alignment.CenterStart"),
        (Some("flex-end") | Some("end"), Some("flex-end") | Some("end")) => {
            Some("Alignment.BottomEnd")
        }
        (Some("flex-end") | Some("end"), _) => Some("Alignment.BottomStart"),
        (_, Some("center")) => Some("Alignment.TopCenter"),
        (_, Some("flex-end") | Some("end")) => Some("Alignment.TopEnd"),
        _ => None,
    }
}

pub(super) const COMPOSE_OVERRIDES_SHIM: &str = r#"// Paperclip Universal Override Adapter (Jetpack Compose)
data class PaperclipStylePatch(
    val color: Color? = null,
    val background: Color? = null,
    val opacity: Float? = null,
    val fontSize: TextUnit? = null,
    val cornerRadius: Dp? = null,
    val padding: PaddingValues? = null,
    val width: Dp? = null,
    val height: Dp? = null,
    val borderColor: Color? = null,
    val borderWidth: Dp? = null,
    val hidden: Boolean? = null,
    val variantStyles: Map<String, PaperclipStylePatch> = emptyMap(),
) {
    fun merged(other: PaperclipStylePatch): PaperclipStylePatch {
        val mergedVariants = when {
            other.variantStyles.isEmpty() -> variantStyles
            variantStyles.isEmpty() -> other.variantStyles
            else -> variantStyles.toMutableMap().apply {
                for ((k, v) in other.variantStyles) {
                    this[k] = this[k]?.merged(v) ?: v
                }
            }
        }
        return PaperclipStylePatch(
            color = other.color ?: color,
            background = other.background ?: background,
            opacity = other.opacity ?: opacity,
            fontSize = other.fontSize ?: fontSize,
            cornerRadius = other.cornerRadius ?: cornerRadius,
            padding = other.padding ?: padding,
            width = other.width ?: width,
            height = other.height ?: height,
            borderColor = other.borderColor ?: borderColor,
            borderWidth = other.borderWidth ?: borderWidth,
            hidden = other.hidden ?: hidden,
            variantStyles = mergedVariants,
        )
    }

    fun resolved(activeVariants: Set<String>): PaperclipStylePatch {
        if (variantStyles.isEmpty()) return this
        val base = copy(variantStyles = emptyMap())
        return applyVariantStyles(variantStyles, base, activeVariants)
    }

    fun resolvedPadding(base: Dp): PaddingValues = padding ?: PaddingValues(base)
    fun resolvedPadding(base: PaddingValues): PaddingValues = padding ?: base

    companion object {
        internal fun applyVariantStyles(
            variantStyles: Map<String, PaperclipStylePatch>,
            base: PaperclipStylePatch,
            activeVariants: Set<String>,
        ): PaperclipStylePatch {
            if (variantStyles.isEmpty() || activeVariants.isEmpty()) return base
            val matched = ArrayList<Triple<String, Int, PaperclipStylePatch>>()
            for ((combo, vPatch) in variantStyles) {
                var rank = 0
                var allMatch = true
                var start = 0
                val len = combo.length
                while (start <= len) {
                    val plus = combo.indexOf('+', start).let { if (it < 0) len else it }
                    if (plus > start) {
                        rank += 1
                        if (!activeVariants.contains(combo.substring(start, plus))) {
                            allMatch = false
                            break
                        }
                    }
                    start = plus + 1
                }
                if (rank > 0 && allMatch) {
                    matched.add(Triple(combo, rank, vPatch))
                }
            }
            if (matched.isEmpty()) return base
            if (matched.size > 1) {
                matched.sortWith(compareBy<Triple<String, Int, PaperclipStylePatch>>({ it.second }, { it.first }))
            }
            var patch = base
            for ((_, _, vPatch) in matched) {
                val resolvedPatch = if (vPatch.variantStyles.isEmpty()) vPatch else vPatch.resolved(activeVariants)
                patch = patch.merged(resolvedPatch)
            }
            return patch
        }

        fun resolve(
            override: PaperclipPartOverride?,
            activeVariants: Set<String>,
        ): PaperclipStylePatch = override?.resolvedStyle(activeVariants) ?: PaperclipStylePatch()
    }
}

data class PaperclipPartOverride(
    val text: String? = null,
    val style: PaperclipStylePatch = PaperclipStylePatch(),
    val variantStyles: Map<String, PaperclipStylePatch> = emptyMap(),
    val attrs: Map<String, String> = emptyMap(),
) {
    fun resolvedStyle(activeVariants: Set<String>): PaperclipStylePatch {
        val base = style.resolved(activeVariants)
        if (variantStyles.isEmpty()) return base
        return PaperclipStylePatch.applyVariantStyles(variantStyles, base, activeVariants)
    }

    companion object {
        fun merge(
            base: PaperclipPartOverride?,
            other: PaperclipPartOverride?,
        ): PaperclipPartOverride? = when {
            base == null -> other
            other == null -> base
            else -> {
                val mergedVariants = base.variantStyles.toMutableMap()
                for ((k, v) in other.variantStyles) {
                    mergedVariants[k] = mergedVariants[k]?.merged(v) ?: v
                }
                PaperclipPartOverride(
                    text = other.text ?: base.text,
                    style = base.style.merged(other.style),
                    variantStyles = mergedVariants,
                    attrs = base.attrs + other.attrs,
                )
            }
        }
    }
}

internal fun Modifier.paperclipOverride(
    override: PaperclipPartOverride?,
    activeVariants: Set<String>,
    skipWidth: Boolean = false,
    skipHeight: Boolean = false,
    skipCornerRadius: Boolean = false,
    skipBackground: Boolean = false,
    skipBorder: Boolean = false,
    skipPadding: Boolean = false,
    skipOpacity: Boolean = false,
): Modifier {
    if (override == null) return this
    val patch = override.resolvedStyle(activeVariants)
    if (patch.hidden == true) return this.size(0.dp)
    var m = this
    if (!skipWidth) patch.width?.let { m = m.width(it) }
    if (!skipHeight) patch.height?.let { m = m.height(it) }
    if (!skipCornerRadius) patch.cornerRadius?.let { m = m.clip(RoundedCornerShape(it)) }
    if (!skipBackground) patch.background?.let { m = m.background(it) }
    if (!skipBorder) patch.borderColor?.let { bc -> m = m.border(patch.borderWidth ?: 1.dp, bc) }
    if (!skipPadding) patch.padding?.let { m = m.padding(it) }
    if (!skipOpacity) patch.opacity?.let { m = m.alpha(it) }
    return m
}

fun Modifier.paperclipStyle(vararg styles: PaperclipStylePatch?): Modifier =
    paperclipStyle(emptySet(), *styles)

fun Modifier.paperclipStyle(
    activeVariants: Set<String>,
    vararg styles: PaperclipStylePatch?,
): Modifier {
    var merged: PaperclipStylePatch? = null
    for (s in styles) {
        if (s != null) {
            val r = s.resolved(activeVariants)
            merged = merged?.merged(r) ?: r
        }
    }
    val patch = merged ?: return this
    if (patch.hidden == true) return this.size(0.dp)
    var m = this
    patch.width?.let { m = m.width(it) }
    patch.height?.let { m = m.height(it) }
    patch.cornerRadius?.let { m = m.clip(RoundedCornerShape(it)) }
    patch.background?.let { m = m.background(it) }
    patch.borderColor?.let { bc -> m = m.border(patch.borderWidth ?: 1.dp, bc) }
    patch.padding?.let { m = m.padding(it) }
    patch.opacity?.let { m = m.alpha(it) }
    return m
}
"#;

pub(super) const COMPOSE_PROVENANCE_SHIM: &str = r#"// Paperclip Universal Dev Provenance Adapter (Jetpack Compose)
data class PaperclipNodeBoundsEntry(
    val id: String,
    val isInstance: Boolean,
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
)

interface PaperclipNodeBoundsSink {
    fun report(entry: PaperclipNodeBoundsEntry)
}

val LocalPaperclipNodeBoundsSink =
    staticCompositionLocalOf<PaperclipNodeBoundsSink?> { null }

fun Modifier.pcNode(id: String): Modifier = this.then(
    composed {
        val sink = LocalPaperclipNodeBoundsSink.current ?: return@composed Modifier
        Modifier.onGloballyPositioned { coords ->
            val rect = coords.boundsInRoot()
            sink.report(
                PaperclipNodeBoundsEntry(
                    id = id,
                    isInstance = false,
                    x = rect.left,
                    y = rect.top,
                    width = rect.width,
                    height = rect.height,
                )
            )
        }
    }
)

fun Modifier.pcInst(id: String): Modifier = this.then(
    composed {
        val sink = LocalPaperclipNodeBoundsSink.current ?: return@composed Modifier
        Modifier.onGloballyPositioned { coords ->
            val rect = coords.boundsInRoot()
            sink.report(
                PaperclipNodeBoundsEntry(
                    id = id,
                    isInstance = true,
                    x = rect.left,
                    y = rect.top,
                    width = rect.width,
                    height = rect.height,
                )
            )
        }
    }
)
"#;

