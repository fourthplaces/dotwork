//! Deterministic `.pc` (`target custom/lottie`) -> standard Bodymovin Lottie JSON baker.
//!
//! Supports both:
//! - Procedural `src: "procedural"` Lottie compositions (`Rect`, `Ellipse`, `Ring`, `Star`,
//!   `Polygon`, `Path`, `Bolt`, `Heart`, `Check`, `ShapeLayer`, `Text`, `TextLayer`, `Marker`)
//!   with resolved Paperclip design tokens and keyframed motion presets, AND
//! - External `.json` / `.lottie` (dotLottie ZIP) assets or bundled presets (`rocket-launch`,
//!   `pulse-orb`, `success-check`, `music-equalizer`) with non-destructive `<ColorSlot>`,
//!   `<Layer>`, `<TextSlot>`, and `<Marker>` overrides baked directly into standard Bodymovin JSON.
//!
//! Emits clean, spec-compliant Bodymovin v5.12.2 JSON (zero internal `_dw*` fields) so native
//! `lottie-ios` (Core Animation), Android `lottie-compose`, and Studio preview runners play the
//! exact same animation at 60/120fps.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use paperclip::ast::{ChildNode, ComponentDecl, ElementNode, Expr};
use paperclip::PcGraph;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LottiePlaybackSpec {
    pub src: String,
    pub playing: bool,
    pub progress: f64,
    pub speed: f64,
    pub loop_mode: String,
    pub direction: String,
    pub marker: String,
    pub fit: String,
    pub background: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LottieColorSlotSpec {
    pub r#match: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BakedLottieAsset {
    pub asset_stem: String,
    pub filename: String,
    pub json: Value,
    pub json_string: String,
    pub playback: LottiePlaybackSpec,
    pub color_slots: Vec<LottieColorSlotSpec>,
}

#[derive(Default)]
pub struct LottieBakeOptions<'a> {
    pub component: Option<&'a str>,
    pub asset_stem: Option<&'a str>,
    pub base_dir: Option<&'a Path>,
    pub extra_files: Option<&'a BTreeMap<String, Vec<u8>>>,
}

struct LayerOverride {
    match_pat: String,
    x: Option<f64>,
    y: Option<f64>,
    scale: Option<f64>,
    rotation: Option<f64>,
    opacity: Option<f64>,
    visible: Option<bool>,
    replace: Option<bool>,
    fill: Option<String>,
    stroke: Option<String>,
    stroke_width: Option<f64>,
    time_offset: Option<f64>,
}

struct TextSlotRule {
    match_pat: String,
    text: String,
    color: Option<String>,
    size: Option<f64>,
}

/// Bake a `target custom/lottie` Paperclip graph into a clean, deterministic standard Bodymovin
/// `.json` asset with all Paperclip tokens, default props, `<ColorSlot>`, `<Layer>`, `<TextSlot>`,
/// and `<Marker>` overrides resolved.
pub fn bake_lottie_json(
    graph: &PcGraph,
    opts: &LottieBakeOptions<'_>,
) -> Result<BakedLottieAsset, String> {
    let doc = graph.entry_doc()?;
    let comp: Option<&ComponentDecl> = opts
        .component
        .and_then(|name| doc.components.iter().find(|c| c.name == name))
        .or_else(|| doc.components.iter().find(|c| c.is_public))
        .or_else(|| doc.components.first());

    // Build prop default lookup for the chosen component so `progress: progress`, `color: tint`, etc. resolve.
    let mut prop_defaults: BTreeMap<String, Value> = BTreeMap::new();
    if let Some(c) = comp {
        for (ns, p) in c.all_props() {
            if let Some(ref def) = p.default {
                let val = resolve_expr_value(graph, &graph.entry, def, &BTreeMap::new());
                match ns {
                    Some(ns_name) => {
                        prop_defaults.insert(format!("{ns_name}.{}", p.name), val);
                    }
                    None => {
                        prop_defaults.insert(p.name.clone(), val);
                    }
                }
            }
        }
    }

    let root_el = comp
        .and_then(|c| c.render.as_ref())
        .or_else(|| doc.frames.first())
        .ok_or_else(|| format!("No renderable Lottie root element found in `{}`", graph.entry))?;

    let lottie_root = find_first_tag(root_el, "Lottie").unwrap_or(root_el);
    let root_args = resolve_element_args(graph, &graph.entry, lottie_root, &prop_defaults);

    let mut drawable_nodes = Vec::new();
    collect_drawable_nodes(lottie_root, &mut drawable_nodes);

    let mut marker_nodes = Vec::new();
    collect_tag_nodes(lottie_root, "Marker", &mut marker_nodes);

    let mut color_slot_nodes = Vec::new();
    collect_tag_nodes(lottie_root, "ColorSlot", &mut color_slot_nodes);

    let mut layer_ov_nodes = Vec::new();
    collect_tag_nodes(lottie_root, "Layer", &mut layer_ov_nodes);

    let mut text_slot_nodes = Vec::new();
    collect_tag_nodes(lottie_root, "TextSlot", &mut text_slot_nodes);

    let default_src = if !drawable_nodes.is_empty() {
        "procedural"
    } else {
        "rocket-launch"
    };
    let effective_src = val_str(root_args.get("src"), default_src);

    let base_from_file = if effective_src != "procedural" {
        load_external_or_preset_lottie(&effective_src, &graph.entry, opts)?
    } else {
        None
    };

    let base_w = base_from_file
        .as_ref()
        .and_then(|v| v.get("w").and_then(Value::as_f64))
        .unwrap_or(512.0);
    let base_h = base_from_file
        .as_ref()
        .and_then(|v| v.get("h").and_then(Value::as_f64))
        .unwrap_or(512.0);
    let base_fr = base_from_file
        .as_ref()
        .and_then(|v| v.get("fr").and_then(Value::as_f64))
        .unwrap_or(60.0);
    let base_ip = base_from_file
        .as_ref()
        .and_then(|v| v.get("ip").and_then(Value::as_f64))
        .unwrap_or(0.0);

    let comp_w = val_num(root_args.get("width"), base_w).max(32.0);
    let comp_h = val_num(root_args.get("height"), base_h).max(32.0);
    let fps = val_num(root_args.get("fps"), base_fr).max(1.0);
    let in_frame = val_num(root_args.get("inFrame"), base_ip);
    let default_out = base_from_file
        .as_ref()
        .and_then(|v| v.get("op").and_then(Value::as_f64))
        .unwrap_or_else(|| {
            (in_frame + val_num(root_args.get("duration"), 2.4).max(0.25) * fps).round()
        });
    let out_frame = val_num(root_args.get("outFrame"), default_out).max(in_frame + 1.0);

    let default_stem = Path::new(&graph.entry)
        .file_stem()
        .and_then(|s| s.to_str())
        .or_else(|| comp.map(|c| c.name.as_str()))
        .unwrap_or("animation");
    let asset_stem = sanitize_lottie_stem(opts.asset_stem.unwrap_or(default_stem));

    let comp_name = lottie_root
        .name
        .clone()
        .or_else(|| comp.map(|c| c.name.clone()))
        .unwrap_or_else(|| asset_stem.clone());

    let mut out_doc = match base_from_file {
        Some(mut loaded) => {
            if let Some(obj) = loaded.as_object_mut() {
                obj.entry("v".to_string())
                    .or_insert_with(|| Value::String("5.12.2".to_string()));
                obj.entry("fr".to_string()).or_insert_with(|| json!(fps));
                obj.entry("ip".to_string()).or_insert_with(|| json!(in_frame));
                obj.entry("op".to_string()).or_insert_with(|| json!(out_frame));
                obj.entry("w".to_string()).or_insert_with(|| json!(comp_w));
                obj.entry("h".to_string()).or_insert_with(|| json!(comp_h));
                obj.entry("assets".to_string()).or_insert_with(|| json!([]));
                obj.entry("layers".to_string()).or_insert_with(|| json!([]));
                obj.entry("markers".to_string()).or_insert_with(|| json!([]));
            }
            loaded
        }
        None => json!({
            "v": "5.12.2",
            "fr": fps,
            "ip": in_frame,
            "op": out_frame,
            "w": comp_w,
            "h": comp_h,
            "nm": comp_name,
            "ddd": 0,
            "assets": [],
            "layers": [],
            "markers": []
        }),
    };

    let doc_w = out_doc.get("w").and_then(Value::as_f64).unwrap_or(comp_w);
    let doc_h = out_doc.get("h").and_then(Value::as_f64).unwrap_or(comp_h);
    let doc_ip = out_doc.get("ip").and_then(Value::as_f64).unwrap_or(in_frame);
    let doc_op = out_doc
        .get("op")
        .and_then(Value::as_f64)
        .unwrap_or(out_frame);

    let mut existing_layers: Vec<Value> = out_doc
        .get("layers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut next_ind: i64 = existing_layers
        .iter()
        .filter_map(|l| l.get("ind").and_then(Value::as_i64))
        .max()
        .unwrap_or(0)
        + 1;

    // Reverse declarative order so later `.pc` siblings render on top (Lottie index 0 is topmost).
    let mut extra_layers = Vec::with_capacity(drawable_nodes.len());
    for node in drawable_nodes.iter().rev() {
        let args = resolve_element_args(graph, &graph.entry, node, &prop_defaults);
        let text_child = first_text_child(graph, &graph.entry, node, &prop_defaults);
        if is_text_tag(&node.tag) {
            extra_layers.push(compile_text_layer(
                node,
                &args,
                text_child.as_deref(),
                next_ind,
                doc_w,
                doc_h,
                doc_ip,
                doc_op,
            ));
        } else {
            extra_layers.push(compile_shape_layer(
                node, &args, next_ind, doc_w, doc_h, doc_ip, doc_op,
            ));
        }
        next_ind += 1;
    }
    if !extra_layers.is_empty() {
        extra_layers.extend(existing_layers);
        existing_layers = extra_layers;
    }

    // Merge `<Marker>` children
    let mut markers: Vec<Value> = out_doc
        .get("markers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for m in &marker_nodes {
        let m_args = resolve_element_args(graph, &graph.entry, m, &prop_defaults);
        let cm = val_str(
            m_args.get("name"),
            m.name.as_deref().unwrap_or("segment"),
        );
        let raw_start = val_num(m_args.get("start"), 0.0);
        let tm = if raw_start > 0.0 && raw_start < 1.0 {
            doc_ip + (doc_op - doc_ip) * raw_start
        } else {
            raw_start
        };
        let dr = val_num(
            m_args.get("duration"),
            ((doc_op - doc_ip) * 0.4).round(),
        )
        .max(1.0);
        let entry = json!({ "cm": cm, "tm": tm, "dr": dr });
        if let Some(pos) = markers
            .iter()
            .position(|existing| existing.get("cm").and_then(Value::as_str) == Some(cm.as_str()))
        {
            markers[pos] = entry;
        } else {
            markers.push(entry);
        }
    }

    // Resolve `<ColorSlot>` rules
    let color_slots: Vec<LottieColorSlotSpec> = color_slot_nodes
        .iter()
        .map(|n| {
            let a = resolve_element_args(graph, &graph.entry, n, &prop_defaults);
            let target_raw = val_str(a.get("target"), "all").to_ascii_lowercase();
            let target = match target_raw.as_str() {
                "fill" => "fill".to_string(),
                "stroke" => "stroke".to_string(),
                _ => "all".to_string(),
            };
            LottieColorSlotSpec {
                r#match: val_str(a.get("match"), "*"),
                color: val_str(a.get("color"), "#52ffd8"),
                opacity: a
                    .get("opacity")
                    .and_then(val_num_opt)
                    .map(|v| v.clamp(0.0, 1.0)),
                target,
            }
        })
        .collect();

    // Resolve `<Layer>` overrides
    let layer_overrides: Vec<LayerOverride> = layer_ov_nodes
        .iter()
        .map(|n| {
            let a = resolve_element_args(graph, &graph.entry, n, &prop_defaults);
            let replace = a.get("replace").and_then(val_bool_opt);
            let explicit_visible = a.get("visible").and_then(val_bool_opt);
            LayerOverride {
                match_pat: val_str(a.get("match"), n.name.as_deref().unwrap_or("")),
                x: a.get("x").and_then(val_num_opt),
                y: a.get("y").and_then(val_num_opt),
                scale: a.get("scale").and_then(val_num_opt),
                rotation: a.get("rotation").and_then(val_num_opt),
                opacity: a
                    .get("opacity")
                    .and_then(val_num_opt)
                    .map(|v| v.clamp(0.0, 1.0)),
                visible: if replace == Some(true) {
                    Some(false)
                } else {
                    explicit_visible
                },
                replace,
                fill: a
                    .get("fill")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                stroke: a
                    .get("stroke")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                stroke_width: a.get("strokeWidth").and_then(val_num_opt),
                time_offset: a.get("timeOffset").and_then(val_num_opt),
            }
        })
        .collect();

    // Resolve `<TextSlot>` overrides
    let text_slots: Vec<TextSlotRule> = text_slot_nodes
        .iter()
        .map(|n| {
            let a = resolve_element_args(graph, &graph.entry, n, &prop_defaults);
            let text_child = first_text_child(graph, &graph.entry, n, &prop_defaults);
            TextSlotRule {
                match_pat: val_str(a.get("match"), n.name.as_deref().unwrap_or("*")),
                text: a
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or(text_child)
                    .unwrap_or_default(),
                color: a
                    .get("color")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                size: a.get("size").and_then(val_num_opt),
            }
        })
        .collect();

    // Apply overrides & strip internal `_dw*` metadata across all layers
    for (idx, layer) in existing_layers.iter_mut().enumerate() {
        apply_layer_baking(
            layer,
            idx,
            doc_w,
            doc_h,
            &color_slots,
            &layer_overrides,
            &text_slots,
        );
    }

    if let Some(obj) = out_doc.as_object_mut() {
        obj.insert("layers".to_string(), Value::Array(existing_layers));
        obj.insert("markers".to_string(), Value::Array(markers));
    }

    let loop_raw = val_str(
        root_args.get("loopMode").or_else(|| root_args.get("loop")),
        "loop",
    )
    .to_ascii_lowercase();
    let loop_mode = match loop_raw.as_str() {
        "bounce" | "pingpong" => "bounce".to_string(),
        "once" | "false" => "once".to_string(),
        _ => "loop".to_string(),
    };
    let dir_raw = val_str(root_args.get("direction"), "forward").to_ascii_lowercase();
    let direction = if dir_raw == "reverse" || dir_raw == "-1" {
        "reverse".to_string()
    } else {
        "forward".to_string()
    };
    let fit_raw = val_str(root_args.get("fit"), "contain").to_ascii_lowercase();
    let fit = match fit_raw.as_str() {
        "cover" => "cover".to_string(),
        "fill" => "fill".to_string(),
        _ => "contain".to_string(),
    };
    let playback = LottiePlaybackSpec {
        src: effective_src,
        playing: val_bool(root_args.get("playing"), true),
        progress: val_num(root_args.get("progress"), 0.25).clamp(0.0, 1.0),
        speed: val_num(root_args.get("speed"), 1.0),
        loop_mode,
        direction,
        marker: val_str(root_args.get("marker"), ""),
        fit,
        background: val_str(root_args.get("background"), "transparent"),
    };

    let json_string = serde_json::to_string_pretty(&out_doc)
        .map_err(|e| format!("serialize baked Lottie JSON: {e}"))?;

    Ok(BakedLottieAsset {
        filename: format!("{asset_stem}.json"),
        asset_stem,
        json: out_doc,
        json_string,
        playback,
        color_slots,
    })
}

fn sanitize_lottie_stem(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = out.trim_matches('-').to_string();
    out.clear();
    if trimmed.is_empty() {
        "animation".to_string()
    } else {
        trimmed
    }
}

fn find_first_tag<'a>(el: &'a ElementNode, tag: &str) -> Option<&'a ElementNode> {
    if el.tag == tag {
        return Some(el);
    }
    for ch in &el.children {
        if let ChildNode::Element(ce) = ch {
            if let Some(found) = find_first_tag(ce, tag) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_tag_nodes<'a>(el: &'a ElementNode, tag: &str, out: &mut Vec<&'a ElementNode>) {
    if el.tag == tag {
        out.push(el);
    }
    for ch in &el.children {
        if let ChildNode::Element(ce) = ch {
            collect_tag_nodes(ce, tag, out);
        }
    }
}

fn shape_tag_to_kind(tag: &str) -> Option<&'static str> {
    match tag {
        "Rect" => Some("rect"),
        "Ellipse" => Some("ellipse"),
        "Ring" => Some("ring"),
        "Star" => Some("star"),
        "Polygon" => Some("polygon"),
        "Path" => Some("path"),
        "Bolt" => Some("bolt"),
        "Heart" => Some("heart"),
        "Check" => Some("check"),
        _ => None,
    }
}

fn is_shape_tag(tag: &str) -> bool {
    tag == "ShapeLayer" || shape_tag_to_kind(tag).is_some()
}

fn is_text_tag(tag: &str) -> bool {
    tag == "Text" || tag == "TextLayer"
}

fn collect_drawable_nodes<'a>(el: &'a ElementNode, out: &mut Vec<&'a ElementNode>) {
    if is_shape_tag(&el.tag) || is_text_tag(&el.tag) {
        out.push(el);
    }
    for ch in &el.children {
        if let ChildNode::Element(ce) = ch {
            collect_drawable_nodes(ce, out);
        }
    }
}

fn resolve_expr_value(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
    prop_defaults: &BTreeMap<String, Value>,
) -> Value {
    match expr {
        Expr::Keyword(name) => {
            if let Some(v) = prop_defaults.get(name) {
                return v.clone();
            }
            let path = paperclip::ast::RefPath {
                segments: vec![name.clone()],
            };
            if let Some((owner, tok)) = graph.resolve_token(file, &path) {
                return resolve_expr_value(graph, &owner, &tok.value, prop_defaults);
            }
            Value::String(name.clone())
        }
        Expr::Var(path) | Expr::Reference(path) => {
            let joined = path.segments.join(".");
            if let Some(v) = prop_defaults.get(&joined) {
                return v.clone();
            }
            if let Some((owner, tok)) = graph.resolve_token(file, path) {
                return resolve_expr_value(graph, &owner, &tok.value, prop_defaults);
            }
            paperclip::expr_to_json_value(expr)
        }
        Expr::Measurement { value, .. } => json!(*value),
        Expr::Number(n) => json!(*n),
        Expr::Bool(b) => json!(*b),
        Expr::Str(s) | Expr::HexColor(s) | Expr::Raw(s) => Value::String(s.clone()),
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => Value::Array(
            items
                .iter()
                .map(|i| resolve_expr_value(graph, file, i, prop_defaults))
                .collect(),
        ),
        other => {
            let resolved = graph.resolve_expr(file, other);
            paperclip::expr_to_json_value(&resolved)
        }
    }
}

fn resolve_element_args(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    prop_defaults: &BTreeMap<String, Value>,
) -> Map<String, Value> {
    let mut map = Map::new();
    for (k, v) in &el.args {
        map.insert(k.clone(), resolve_expr_value(graph, file, v, prop_defaults));
    }
    map
}

fn first_text_child(
    graph: &PcGraph,
    file: &str,
    el: &ElementNode,
    prop_defaults: &BTreeMap<String, Value>,
) -> Option<String> {
    for ch in &el.children {
        if let ChildNode::Text { value, .. } = ch {
            let v = resolve_expr_value(graph, file, value, prop_defaults);
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn val_num_opt(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => {
            let trimmed = s.trim();
            let stripped = trimmed
                .strip_suffix("px")
                .or_else(|| trimmed.strip_suffix("deg"))
                .or_else(|| trimmed.strip_suffix('%'))
                .or_else(|| trimmed.strip_suffix('s'))
                .unwrap_or(trimmed);
            stripped.trim().parse::<f64>().ok().filter(|x| x.is_finite())
        }
        _ => None,
    }
}

fn val_num(v: Option<&Value>, fallback: f64) -> f64 {
    v.and_then(val_num_opt).unwrap_or(fallback)
}

fn val_bool_opt(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_f64().map(|x| x != 0.0),
        _ => None,
    }
}

fn val_bool(v: Option<&Value>, fallback: bool) -> bool {
    v.and_then(val_bool_opt).unwrap_or(fallback)
}

fn val_str(v: Option<&Value>, fallback: &str) -> String {
    match v {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => fallback.to_string(),
    }
}

fn parse_color_rgba01(raw: &str, fallback: [f64; 4]) -> [f64; 4] {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let hex_u8 = |hi: u8, lo: u8| -> Option<u8> {
            let h = (hi as char).to_digit(16)?;
            let l = (lo as char).to_digit(16)?;
            Some(((h << 4) | l) as u8)
        };
        match bytes.len() {
            3 => {
                if let (Some(r), Some(g), Some(b)) = (
                    hex_u8(bytes[0], bytes[0]),
                    hex_u8(bytes[1], bytes[1]),
                    hex_u8(bytes[2], bytes[2]),
                ) {
                    return [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0];
                }
            }
            4 => {
                if let (Some(r), Some(g), Some(b), Some(a)) = (
                    hex_u8(bytes[0], bytes[0]),
                    hex_u8(bytes[1], bytes[1]),
                    hex_u8(bytes[2], bytes[2]),
                    hex_u8(bytes[3], bytes[3]),
                ) {
                    return [
                        r as f64 / 255.0,
                        g as f64 / 255.0,
                        b as f64 / 255.0,
                        a as f64 / 255.0,
                    ];
                }
            }
            6 => {
                if let (Some(r), Some(g), Some(b)) = (
                    hex_u8(bytes[0], bytes[1]),
                    hex_u8(bytes[2], bytes[3]),
                    hex_u8(bytes[4], bytes[5]),
                ) {
                    return [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0];
                }
            }
            8 => {
                if let (Some(r), Some(g), Some(b), Some(a)) = (
                    hex_u8(bytes[0], bytes[1]),
                    hex_u8(bytes[2], bytes[3]),
                    hex_u8(bytes[4], bytes[5]),
                    hex_u8(bytes[6], bytes[7]),
                ) {
                    return [
                        r as f64 / 255.0,
                        g as f64 / 255.0,
                        b as f64 / 255.0,
                        a as f64 / 255.0,
                    ];
                }
            }
            _ => {}
        }
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let nums: Vec<f64> = inner
            .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse::<f64>().ok())
            .collect();
        if nums.len() >= 3 {
            let r = (nums[0] / 255.0).clamp(0.0, 1.0);
            let g = (nums[1] / 255.0).clamp(0.0, 1.0);
            let b = (nums[2] / 255.0).clamp(0.0, 1.0);
            let a = nums.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            return [r, g, b, a];
        }
    }
    fallback
}

fn rgba01_to_hex(rgba: [f64; 4]) -> String {
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn smooth_ease() -> (Value, Value) {
    (json!({ "x": 0.42, "y": 0 }), json!({ "x": 0.58, "y": 1 }))
}

fn snappy_ease() -> (Value, Value) {
    (json!({ "x": 0.22, "y": 1 }), json!({ "x": 0.36, "y": 1 }))
}

fn kf_eased(t: f64, s: Value, e: Value, ease: &(Value, Value)) -> Value {
    json!({
        "t": t,
        "s": s,
        "e": e,
        "o": ease.0,
        "i": ease.1,
    })
}

fn make_heart_bezier(r: f64) -> Value {
    let s = r / 50.0;
    json!({
        "c": true,
        "v": [[0.0, -18.0 * s], [44.0 * s, -12.0 * s], [0.0, 44.0 * s], [-44.0 * s, -12.0 * s]],
        "i": [[-14.0 * s, -22.0 * s], [0.0, -30.0 * s], [28.0 * s, -12.0 * s], [0.0, 22.0 * s]],
        "o": [[14.0 * s, -22.0 * s], [0.0, 22.0 * s], [-28.0 * s, -12.0 * s], [0.0, -30.0 * s]],
    })
}

fn make_bolt_bezier(r: f64) -> Value {
    let s = r / 50.0;
    let pts = [
        [8.0 * s, -48.0 * s],
        [-30.0 * s, 4.0 * s],
        [-4.0 * s, 4.0 * s],
        [-12.0 * s, 48.0 * s],
        [32.0 * s, -8.0 * s],
        [4.0 * s, -8.0 * s],
    ];
    let zeros = [[0.0, 0.0]; 6];
    json!({ "c": true, "v": pts, "i": zeros, "o": zeros })
}

fn make_check_bezier(r: f64) -> Value {
    let s = r / 50.0;
    let pts = [[-34.0 * s, 2.0 * s], [-10.0 * s, 26.0 * s], [36.0 * s, -24.0 * s]];
    let zeros = [[0.0, 0.0]; 3];
    json!({ "c": false, "v": pts, "i": zeros, "o": zeros })
}

/// Parse an SVG path `d` string (`M/L/H/V/C/Q/Z`, absolute & relative) into a Bodymovin Bezier shape.
pub fn parse_svg_path_to_lottie_bezier(d: &str) -> Value {
    let mut tokens: Vec<String> = Vec::new();
    let chars: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_ascii_alphabetic() {
            tokens.push(ch.to_string());
            i += 1;
        } else if ch == '-' || ch == '+' || ch == '.' || ch.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut seen_dot = ch == '.';
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if (c == 'e' || c == 'E') && i + 1 < chars.len() {
                    i += 1;
                    if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            tokens.push(chars[start..i].iter().collect());
        } else {
            i += 1;
        }
    }

    let mut v: Vec<[f64; 2]> = Vec::new();
    let mut inp: Vec<[f64; 2]> = Vec::new();
    let mut outp: Vec<[f64; 2]> = Vec::new();
    let mut closed = false;
    let (mut cx, mut cy, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
    let mut idx = 0usize;
    let mut cmd: Option<char> = None;

    let read_num = |tokens: &[String], idx: &mut usize| -> f64 {
        if *idx < tokens.len() {
            let n = tokens[*idx].parse::<f64>().unwrap_or(0.0);
            *idx += 1;
            n
        } else {
            0.0
        }
    };

    while idx < tokens.len() {
        if tokens[idx].len() == 1 && tokens[idx].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            cmd = tokens[idx].chars().next();
            idx += 1;
        }
        let Some(c) = cmd else {
            break;
        };
        let rel = c.is_ascii_lowercase();
        let upper = c.to_ascii_uppercase();
        match upper {
            'Z' => {
                closed = true;
                cx = sx;
                cy = sy;
                cmd = None;
            }
            'M' => {
                let nx = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let ny = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                cx = nx;
                cy = ny;
                sx = nx;
                sy = ny;
                v.push([cx, cy]);
                inp.push([0.0, 0.0]);
                outp.push([0.0, 0.0]);
                cmd = Some(if rel { 'l' } else { 'L' });
            }
            'L' | 'H' | 'V' => {
                let nx = if upper == 'V' {
                    cx
                } else {
                    (if rel { cx } else { 0.0 }) + read_num(&tokens, &mut idx)
                };
                let ny = if upper == 'H' {
                    cy
                } else {
                    (if rel { cy } else { 0.0 }) + read_num(&tokens, &mut idx)
                };
                cx = nx;
                cy = ny;
                v.push([cx, cy]);
                inp.push([0.0, 0.0]);
                outp.push([0.0, 0.0]);
            }
            'C' => {
                let c1x = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let c1y = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                let c2x = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let c2y = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                let nx = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let ny = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                if v.is_empty() {
                    v.push([cx, cy]);
                    inp.push([0.0, 0.0]);
                    outp.push([0.0, 0.0]);
                }
                if let Some(last_o) = outp.last_mut() {
                    *last_o = [c1x - cx, c1y - cy];
                }
                v.push([nx, ny]);
                inp.push([c2x - nx, c2y - ny]);
                outp.push([0.0, 0.0]);
                cx = nx;
                cy = ny;
            }
            'Q' => {
                let qx = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let qy = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                let nx = if rel { cx } else { 0.0 } + read_num(&tokens, &mut idx);
                let ny = if rel { cy } else { 0.0 } + read_num(&tokens, &mut idx);
                let c1x = cx + (2.0 / 3.0) * (qx - cx);
                let c1y = cy + (2.0 / 3.0) * (qy - cy);
                let c2x = nx + (2.0 / 3.0) * (qx - nx);
                let c2y = ny + (2.0 / 3.0) * (qy - ny);
                if v.is_empty() {
                    v.push([cx, cy]);
                    inp.push([0.0, 0.0]);
                    outp.push([0.0, 0.0]);
                }
                if let Some(last_o) = outp.last_mut() {
                    *last_o = [c1x - cx, c1y - cy];
                }
                v.push([nx, ny]);
                inp.push([c2x - nx, c2y - ny]);
                outp.push([0.0, 0.0]);
                cx = nx;
                cy = ny;
            }
            _ => {
                idx += 1;
            }
        }
    }

    json!({ "c": closed, "v": v, "i": inp, "o": outp })
}

#[allow(clippy::too_many_arguments)]
fn compile_shape_layer(
    node: &ElementNode,
    args: &Map<String, Value>,
    ind: i64,
    comp_w: f64,
    comp_h: f64,
    in_frame: f64,
    out_frame: f64,
) -> Value {
    let shape_kind = shape_tag_to_kind(&node.tag)
        .map(str::to_string)
        .unwrap_or_else(|| val_str(args.get("shape"), "ellipse").to_ascii_lowercase());
    let x = val_num(args.get("x"), comp_w * 0.5);
    let y = val_num(args.get("y"), comp_h * 0.5);
    let default_dim = val_num(args.get("radius"), 64.0) * 2.0;
    let width = val_num(args.get("width"), default_dim);
    let height = val_num(args.get("height"), default_dim);
    let radius = val_num(args.get("radius"), width.min(height) * 0.5);
    let points = val_num(args.get("points"), 5.0).round().max(3.0);
    let inner_radius = val_num(args.get("innerRadius"), radius * 0.46);
    let corner_radius = val_num(args.get("cornerRadius"), 12.0).max(0.0);
    let fill_str = args
        .get("fill")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let stroke_str = args
        .get("stroke")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let default_sw = if !stroke_str.is_empty() && stroke_str != "none" {
        6.0
    } else if matches!(shape_kind.as_str(), "ring" | "check") {
        8.0
    } else {
        0.0
    };
    let stroke_width = val_num(args.get("strokeWidth"), default_sw).max(0.0);
    let opacity = val_num(args.get("opacity"), 1.0).clamp(0.0, 1.0) * 100.0;
    let rotation = val_num(args.get("rotation"), 0.0);
    let scale = val_num(args.get("scale"), 1.0) * 100.0;
    let motion = val_str(args.get("motion"), "none").to_ascii_lowercase();
    let motion_amount = val_num(args.get("motionAmount"), 1.0);
    let delay = val_num(args.get("delay"), 0.0).clamp(0.0, 0.85);
    let layer_in = val_num(args.get("inFrame"), in_frame);
    let layer_out = val_num(args.get("outFrame"), out_frame);
    let span = (layer_out - layer_in).max(1.0);
    let t0 = layer_in + span * delay * 0.5;
    let t_mid = layer_in + span * 0.5;
    let t1 = layer_out;

    let mut group_items: Vec<Value> = Vec::new();
    match shape_kind.as_str() {
        "rect" => {
            group_items.push(json!({
                "ty": "rc",
                "nm": "Rect",
                "p": { "a": 0, "k": [0, 0] },
                "s": { "a": 0, "k": [width, height] },
                "r": { "a": 0, "k": corner_radius },
            }));
        }
        "ellipse" | "ring" => {
            group_items.push(json!({
                "ty": "el",
                "nm": if shape_kind == "ring" { "Ring" } else { "Ellipse" },
                "p": { "a": 0, "k": [0, 0] },
                "s": { "a": 0, "k": [width, height] },
            }));
        }
        "star" | "polygon" => {
            group_items.push(json!({
                "ty": "sr",
                "nm": if shape_kind == "star" { "Star" } else { "Polygon" },
                "sy": if shape_kind == "star" { 1 } else { 2 },
                "pt": { "a": 0, "k": points },
                "p": { "a": 0, "k": [0, 0] },
                "r": { "a": 0, "k": 0 },
                "or": { "a": 0, "k": radius },
                "ir": { "a": 0, "k": inner_radius },
                "os": { "a": 0, "k": 0 },
                "is": { "a": 0, "k": 0 },
            }));
        }
        "heart" => {
            group_items.push(json!({
                "ty": "sh",
                "nm": "Heart",
                "ks": { "a": 0, "k": make_heart_bezier(radius) },
            }));
        }
        "bolt" => {
            group_items.push(json!({
                "ty": "sh",
                "nm": "Bolt",
                "ks": { "a": 0, "k": make_bolt_bezier(radius) },
            }));
        }
        "check" => {
            group_items.push(json!({
                "ty": "sh",
                "nm": "Check",
                "ks": { "a": 0, "k": make_check_bezier(radius) },
            }));
        }
        "path" => {
            let path_data = val_str(
                args.get("pathData"),
                "M -40 0 C -20 -40 20 -40 40 0 C 20 40 -20 40 -40 0 Z",
            );
            group_items.push(json!({
                "ty": "sh",
                "nm": "Path",
                "ks": { "a": 0, "k": parse_svg_path_to_lottie_bezier(&path_data) },
            }));
        }
        _ => {
            group_items.push(json!({
                "ty": "el",
                "nm": "Ellipse",
                "p": { "a": 0, "k": [0, 0] },
                "s": { "a": 0, "k": [width, height] },
            }));
        }
    }

    let ease = smooth_ease();
    let snap = snappy_ease();

    let has_explicit_trim = args.contains_key("trimStart")
        || args.contains_key("trimEnd")
        || args.contains_key("trimOffset");
    if has_explicit_trim || motion == "draw" {
        let trim_start = val_num(args.get("trimStart"), 0.0).clamp(0.0, 100.0);
        let trim_end = val_num(args.get("trimEnd"), 100.0).clamp(0.0, 100.0);
        let trim_offset = val_num(args.get("trimOffset"), 0.0);
        let e_prop = if motion == "draw" {
            json!({
                "a": 1,
                "k": [
                    kf_eased(t0, json!([0.0]), json!([trim_end]), &snap),
                    kf_eased(layer_in + span * 0.55, json!([trim_end]), json!([trim_end]), &snap),
                    { "t": t1, "s": [trim_end] },
                ]
            })
        } else {
            json!({ "a": 0, "k": trim_end })
        };
        let o_prop = if motion == "draw" {
            json!({
                "a": 1,
                "k": [
                    { "t": layer_in, "s": [trim_offset], "e": [trim_offset + 360.0 * motion_amount] },
                    { "t": t1, "s": [trim_offset + 360.0 * motion_amount] },
                ]
            })
        } else {
            json!({ "a": 0, "k": trim_offset })
        };
        group_items.push(json!({
            "ty": "tm",
            "nm": "Trim Paths",
            "s": { "a": 0, "k": trim_start },
            "e": e_prop,
            "o": o_prop,
            "m": 1,
        }));
    }

    // Stroke
    let effective_stroke = if !stroke_str.is_empty() {
        stroke_str
    } else if matches!(shape_kind.as_str(), "ring" | "check") {
        if !fill_str.is_empty() {
            fill_str
        } else {
            "#52ffd8"
        }
    } else {
        ""
    };
    if !effective_stroke.is_empty() && effective_stroke != "none" && stroke_width > 0.0 {
        let rgba = parse_color_rgba01(effective_stroke, [0.32, 1.0, 0.85, 1.0]);
        let dash_len = val_num(args.get("dashLength"), 0.0);
        let dash_gap = val_num(args.get("dashGap"), dash_len);
        let mut st = json!({
            "ty": "st",
            "nm": "Stroke",
            "c": { "a": 0, "k": rgba },
            "o": { "a": 0, "k": 100 },
            "w": { "a": 0, "k": stroke_width },
            "lc": 2,
            "lj": 2,
            "ml": 4,
        });
        if dash_len > 0.0 {
            if let Some(obj) = st.as_object_mut() {
                obj.insert(
                    "d".to_string(),
                    json!([
                        { "n": "d", "v": { "a": 0, "k": dash_len } },
                        { "n": "g", "v": { "a": 0, "k": dash_gap } },
                    ]),
                );
            }
        }
        group_items.push(st);
    }

    // Fill
    let should_fill = fill_str != "none"
        && fill_str != "transparent"
        && (!fill_str.is_empty() || !matches!(shape_kind.as_str(), "ring" | "check"));
    if should_fill {
        let rgba = parse_color_rgba01(
            if fill_str.is_empty() { "#7c3aed" } else { fill_str },
            [0.49, 0.23, 0.93, 1.0],
        );
        group_items.push(json!({
            "ty": "fl",
            "nm": "Fill",
            "c": { "a": 0, "k": rgba },
            "o": { "a": 0, "k": 100 },
        }));
    }

    group_items.push(json!({
        "ty": "tr",
        "p": { "a": 0, "k": [0, 0] },
        "a": { "a": 0, "k": [0, 0] },
        "s": { "a": 0, "k": [100, 100] },
        "r": { "a": 0, "k": 0 },
        "o": { "a": 0, "k": 100 },
    }));

    let mut ks = json!({
        "a": { "a": 0, "k": [0, 0, 0] },
        "p": { "a": 0, "k": [x, y, 0] },
        "s": { "a": 0, "k": [scale, scale, 100] },
        "r": { "a": 0, "k": rotation },
        "o": { "a": 0, "k": opacity },
    });

    if let Some(ks_obj) = ks.as_object_mut() {
        match motion.as_str() {
            "pulse" => {
                let peak = scale * (1.0 + 0.16 * motion_amount);
                ks_obj.insert(
                    "s".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([scale, scale, 100]), json!([peak, peak, 100]), &ease),
                            kf_eased(t_mid, json!([peak, peak, 100]), json!([scale, scale, 100]), &ease),
                            { "t": t1, "s": [scale, scale, 100] },
                        ]
                    }),
                );
            }
            "float" => {
                let amp = 18.0 * motion_amount;
                ks_obj.insert(
                    "p".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([x, y, 0]), json!([x, y - amp, 0]), &ease),
                            kf_eased(t_mid, json!([x, y - amp, 0]), json!([x, y, 0]), &ease),
                            { "t": t1, "s": [x, y, 0] },
                        ]
                    }),
                );
            }
            "bounce" => {
                let amp = 34.0 * motion_amount;
                let t_q1 = layer_in + span * 0.25;
                let t_q3 = layer_in + span * 0.75;
                ks_obj.insert(
                    "p".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([x, y, 0]), json!([x, y - amp, 0]), &snap),
                            kf_eased(t_q1, json!([x, y - amp, 0]), json!([x, y, 0]), &ease),
                            kf_eased(t_mid, json!([x, y, 0]), json!([x, y - amp * 0.45, 0]), &snap),
                            kf_eased(t_q3, json!([x, y - amp * 0.45, 0]), json!([x, y, 0]), &ease),
                            { "t": t1, "s": [x, y, 0] },
                        ]
                    }),
                );
                ks_obj.insert(
                    "s".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([scale * 1.12, scale * 0.88, 100]), json!([scale * 0.94, scale * 1.08, 100]), &snap),
                            kf_eased(t_q1, json!([scale * 0.94, scale * 1.08, 100]), json!([scale * 1.08, scale * 0.92, 100]), &ease),
                            kf_eased(t_mid, json!([scale * 1.08, scale * 0.92, 100]), json!([scale, scale, 100]), &ease),
                            { "t": t1, "s": [scale * 1.12, scale * 0.88, 100] },
                        ]
                    }),
                );
            }
            "spin" => {
                let deg = 360.0 * motion_amount;
                ks_obj.insert(
                    "r".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            { "t": layer_in, "s": [rotation], "e": [rotation + deg] },
                            { "t": t1, "s": [rotation + deg] },
                        ]
                    }),
                );
            }
            "orbit" => {
                let rx = 28.0 * motion_amount;
                let ry = 20.0 * motion_amount;
                let t25 = layer_in + span * 0.25;
                let t50 = layer_in + span * 0.5;
                let t75 = layer_in + span * 0.75;
                ks_obj.insert(
                    "p".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([x + rx, y, 0]), json!([x, y - ry, 0]), &ease),
                            kf_eased(t25, json!([x, y - ry, 0]), json!([x - rx, y, 0]), &ease),
                            kf_eased(t50, json!([x - rx, y, 0]), json!([x, y + ry, 0]), &ease),
                            kf_eased(t75, json!([x, y + ry, 0]), json!([x + rx, y, 0]), &ease),
                            { "t": t1, "s": [x + rx, y, 0] },
                        ]
                    }),
                );
            }
            "pop" => {
                let t_pop = layer_in + span * (delay * 0.4 + 0.18);
                let t_settle = layer_in + span * (delay * 0.4 + 0.34);
                ks_obj.insert(
                    "s".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([0, 0, 100]), json!([scale * 1.18, scale * 1.18, 100]), &snap),
                            kf_eased(t_pop, json!([scale * 1.18, scale * 1.18, 100]), json!([scale, scale, 100]), &ease),
                            { "t": t_settle, "s": [scale, scale, 100] },
                        ]
                    }),
                );
                ks_obj.insert(
                    "o".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([0]), json!([opacity]), &snap),
                            { "t": t_pop, "s": [opacity] },
                        ]
                    }),
                );
            }
            "wave" => {
                let amp = 14.0 * motion_amount;
                let t33 = layer_in + span * 0.33;
                let t66 = layer_in + span * 0.66;
                ks_obj.insert(
                    "r".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(layer_in, json!([rotation - amp]), json!([rotation + amp]), &ease),
                            kf_eased(t33, json!([rotation + amp]), json!([rotation - amp * 0.6]), &ease),
                            kf_eased(t66, json!([rotation - amp * 0.6]), json!([rotation - amp]), &ease),
                            { "t": t1, "s": [rotation - amp] },
                        ]
                    }),
                );
            }
            "wiggle" => {
                let amp = 10.0 * motion_amount;
                let steps = 6usize;
                let mut kfs = Vec::with_capacity(steps + 1);
                for s in 0..=steps {
                    let f = layer_in + (span * s as f64) / steps as f64;
                    let sign = if s % 2 == 0 { 1.0 } else { -1.0 };
                    let cur = if s == 0 || s == steps {
                        json!([x, y, 0])
                    } else {
                        json!([x + sign * amp, y - sign * amp * 0.4, 0])
                    };
                    if s < steps {
                        let next_sign = if (s + 1) % 2 == 0 { 1.0 } else { -1.0 };
                        let nxt = if s + 1 == steps {
                            json!([x, y, 0])
                        } else {
                            json!([x + next_sign * amp, y - next_sign * amp * 0.4, 0])
                        };
                        kfs.push(kf_eased(f, cur, nxt, &ease));
                    } else {
                        kfs.push(json!({ "t": f, "s": cur }));
                    }
                }
                ks_obj.insert("p".to_string(), json!({ "a": 1, "k": kfs }));
            }
            _ => {}
        }
    }

    let nm = val_str(
        args.get("name"),
        node.name
            .as_deref()
            .unwrap_or(&format!("{shape_kind}-{ind}")),
    );
    json!({
        "ddd": 0,
        "ind": ind,
        "ty": 4,
        "nm": nm,
        "sr": 1,
        "ks": ks,
        "ip": layer_in,
        "op": layer_out,
        "st": layer_in,
        "bm": 0,
        "shapes": [
            {
                "ty": "gr",
                "nm": "Shape Group",
                "it": group_items,
            }
        ],
    })
}

#[allow(clippy::too_many_arguments)]
fn compile_text_layer(
    node: &ElementNode,
    args: &Map<String, Value>,
    text_child: Option<&str>,
    ind: i64,
    comp_w: f64,
    comp_h: f64,
    in_frame: f64,
    out_frame: f64,
) -> Value {
    let text = args
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| text_child.map(str::to_string))
        .unwrap_or_else(|| "Dotwork".to_string());
    let x = val_num(args.get("x"), comp_w * 0.5);
    let y = val_num(args.get("y"), comp_h * 0.82);
    let size = val_num(args.get("size"), 28.0).max(8.0);
    let color_str = val_str(args.get("color"), "#f8fafc");
    let [cr, cg, cb, _] = parse_color_rgba01(&color_str, [0.97, 0.98, 0.99, 1.0]);
    let align = val_str(args.get("align"), "center").to_ascii_lowercase();
    let j = match align.as_str() {
        "left" => 0,
        "right" => 1,
        _ => 2,
    };
    let opacity = val_num(args.get("opacity"), 1.0).clamp(0.0, 1.0) * 100.0;
    let motion = val_str(args.get("motion"), "none").to_ascii_lowercase();
    let span = (out_frame - in_frame).max(1.0);
    let ease = smooth_ease();
    let snap = snappy_ease();

    let mut ks = json!({
        "a": { "a": 0, "k": [0, 0, 0] },
        "p": { "a": 0, "k": [x, y, 0] },
        "s": { "a": 0, "k": [100, 100, 100] },
        "r": { "a": 0, "k": 0 },
        "o": { "a": 0, "k": opacity },
    });
    if let Some(ks_obj) = ks.as_object_mut() {
        match motion.as_str() {
            "float" => {
                ks_obj.insert(
                    "p".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(in_frame, json!([x, y, 0]), json!([x, y - 10.0, 0]), &ease),
                            kf_eased(in_frame + span * 0.5, json!([x, y - 10.0, 0]), json!([x, y, 0]), &ease),
                            { "t": out_frame, "s": [x, y, 0] },
                        ]
                    }),
                );
            }
            "pulse" => {
                ks_obj.insert(
                    "s".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(in_frame, json!([100, 100, 100]), json!([108, 108, 100]), &ease),
                            kf_eased(in_frame + span * 0.5, json!([108, 108, 100]), json!([100, 100, 100]), &ease),
                            { "t": out_frame, "s": [100, 100, 100] },
                        ]
                    }),
                );
            }
            "pop" | "fade" => {
                let t_in = in_frame + span * 0.2;
                ks_obj.insert(
                    "o".to_string(),
                    json!({
                        "a": 1,
                        "k": [
                            kf_eased(in_frame, json!([0]), json!([opacity]), &snap),
                            { "t": t_in, "s": [opacity] },
                        ]
                    }),
                );
                if motion == "pop" {
                    ks_obj.insert(
                        "s".to_string(),
                        json!({
                            "a": 1,
                            "k": [
                                kf_eased(in_frame, json!([82, 82, 100]), json!([105, 105, 100]), &snap),
                                kf_eased(t_in, json!([105, 105, 100]), json!([100, 100, 100]), &ease),
                                { "t": in_frame + span * 0.35, "s": [100, 100, 100] },
                            ]
                        }),
                    );
                }
            }
            _ => {}
        }
    }

    let nm = val_str(
        args.get("name"),
        node.name.as_deref().unwrap_or(&format!("text-{ind}")),
    );
    let font = val_str(args.get("font"), "Inter, system-ui, sans-serif");
    json!({
        "ddd": 0,
        "ind": ind,
        "ty": 5,
        "nm": nm,
        "sr": 1,
        "ks": ks,
        "ip": in_frame,
        "op": out_frame,
        "st": in_frame,
        "bm": 0,
        "t": {
            "d": {
                "k": [
                    {
                        "t": 0,
                        "s": {
                            "t": text,
                            "s": size,
                            "f": font,
                            "fc": [cr, cg, cb],
                            "j": j,
                            "lh": size * 1.2,
                        }
                    }
                ]
            }
        }
    })
}

fn matches_pattern(candidate: &str, pattern: &str, index: Option<usize>) -> bool {
    let p = pattern.trim().to_ascii_lowercase();
    if p.is_empty() {
        return false;
    }
    if p == "*" {
        return true;
    }
    if let Some(idx) = index {
        if p == idx.to_string() || p == format!("#{idx}") {
            return true;
        }
    }
    let c = candidate.trim().to_ascii_lowercase();
    if c == p {
        return true;
    }
    if p.contains('*') {
        let parts: Vec<&str> = p.split('*').collect();
        let mut cursor = c.as_str();
        for (i, part) in parts.iter().enumerate() {
            if part.is_empty() {
                continue;
            }
            if i == 0 {
                if !cursor.starts_with(part) {
                    return false;
                }
                cursor = &cursor[part.len()..];
            } else if i == parts.len() - 1 {
                if !cursor.ends_with(part) {
                    return false;
                }
            } else if let Some(pos) = cursor.find(part) {
                cursor = &cursor[pos + part.len()..];
            } else {
                return false;
            }
        }
        return true;
    }
    c.contains(&p)
}

fn rewrite_color_for_slot(
    cur_hex: &str,
    layer_name: &str,
    shape_name: &str,
    kind: &str,
    color_slots: &[LottieColorSlotSpec],
    layer_ov: Option<&LayerOverride>,
) -> Option<String> {
    if kind == "fill" {
        if let Some(ref f) = layer_ov.and_then(|o| o.fill.as_ref()) {
            return Some((*f).clone());
        }
    }
    if kind == "stroke" {
        if let Some(ref s) = layer_ov.and_then(|o| o.stroke.as_ref()) {
            return Some((*s).clone());
        }
    }
    let lower_hex = cur_hex.to_ascii_lowercase();
    for slot in color_slots {
        if slot.target != "all" && slot.target != kind {
            continue;
        }
        if slot.r#match.to_ascii_lowercase() == lower_hex
            || matches_pattern(layer_name, &slot.r#match, None)
            || matches_pattern(shape_name, &slot.r#match, None)
        {
            return Some(slot.color.clone());
        }
    }
    None
}

fn patch_shape_items(
    items: &mut [Value],
    layer_name: &str,
    color_slots: &[LottieColorSlotSpec],
    layer_ov: Option<&LayerOverride>,
) {
    for item in items.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        let ty = obj
            .get("ty")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if ty == "gr" {
            if let Some(children) = obj.get_mut("it").and_then(Value::as_array_mut) {
                patch_shape_items(children, layer_name, color_slots, layer_ov);
            }
            continue;
        }
        if ty == "fl" || ty == "st" {
            let kind = if ty == "fl" { "fill" } else { "stroke" };
            let shape_name = obj
                .get("nm")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let cur_rgba = obj
                .get("c")
                .and_then(|c| c.get("k"))
                .and_then(Value::as_array)
                .filter(|arr| arr.iter().all(Value::is_number))
                .map(|arr| {
                    [
                        arr.first().and_then(Value::as_f64).unwrap_or(1.0),
                        arr.get(1).and_then(Value::as_f64).unwrap_or(1.0),
                        arr.get(2).and_then(Value::as_f64).unwrap_or(1.0),
                        arr.get(3).and_then(Value::as_f64).unwrap_or(1.0),
                    ]
                });
            if let Some(rgba) = cur_rgba {
                let cur_hex = rgba01_to_hex(rgba);
                if let Some(next_hex) = rewrite_color_for_slot(
                    &cur_hex,
                    layer_name,
                    &shape_name,
                    kind,
                    color_slots,
                    layer_ov,
                ) {
                    let next_rgba = parse_color_rgba01(&next_hex, rgba);
                    obj.insert("c".to_string(), json!({ "a": 0, "k": next_rgba }));
                }
            }
            if ty == "st" {
                if let Some(sw) = layer_ov.and_then(|o| o.stroke_width) {
                    obj.insert("w".to_string(), json!({ "a": 0, "k": sw }));
                }
            }
        }
    }
}

fn apply_layer_baking(
    layer: &mut Value,
    idx: usize,
    doc_w: f64,
    doc_h: f64,
    color_slots: &[LottieColorSlotSpec],
    layer_overrides: &[LayerOverride],
    text_slots: &[TextSlotRule],
) {
    let Some(obj) = layer.as_object_mut() else {
        return;
    };
    // Strip internal Dotwork metadata fields from baked standard Bodymovin output.
    obj.retain(|k, _| !k.starts_with("_dw"));

    let nm = obj
        .get("nm")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Layer {}", idx + 1));
    let ty = obj.get("ty").and_then(Value::as_i64).unwrap_or(-1);
    let ov = layer_overrides
        .iter()
        .find(|o| matches_pattern(&nm, &o.match_pat, Some(idx)));

    if let Some(o) = ov {
        if o.replace == Some(true) || o.visible == Some(false) {
            obj.insert("hd".to_string(), Value::Bool(true));
        }
        if let Some(ks) = obj.get_mut("ks").and_then(Value::as_object_mut) {
            if o.x.is_some() || o.y.is_some() {
                let cur = ks
                    .get("p")
                    .and_then(|p| p.get("k"))
                    .and_then(Value::as_array)
                    .filter(|arr| arr.iter().all(Value::is_number))
                    .map(|arr| {
                        [
                            arr.first().and_then(Value::as_f64).unwrap_or(doc_w * 0.5),
                            arr.get(1).and_then(Value::as_f64).unwrap_or(doc_h * 0.5),
                            arr.get(2).and_then(Value::as_f64).unwrap_or(0.0),
                        ]
                    })
                    .unwrap_or([doc_w * 0.5, doc_h * 0.5, 0.0]);
                ks.insert(
                    "p".to_string(),
                    json!({ "a": 0, "k": [o.x.unwrap_or(cur[0]), o.y.unwrap_or(cur[1]), cur[2]] }),
                );
            }
            if let Some(sc) = o.scale {
                if let Some(s_val) = ks.get_mut("s") {
                    scale_animatable_vec(s_val, sc);
                } else {
                    ks.insert(
                        "s".to_string(),
                        json!({ "a": 0, "k": [100.0 * sc, 100.0 * sc, 100.0 * sc] }),
                    );
                }
            }
            if let Some(rot) = o.rotation {
                if let Some(r_val) = ks.get_mut("r") {
                    offset_animatable_scalar(r_val, rot);
                } else {
                    ks.insert("r".to_string(), json!({ "a": 0, "k": rot }));
                }
            }
            if let Some(op) = o.opacity {
                if let Some(o_val) = ks.get_mut("o") {
                    scale_animatable_scalar(o_val, op);
                } else {
                    ks.insert("o".to_string(), json!({ "a": 0, "k": 100.0 * op }));
                }
            }
        }
        if let Some(dt) = o.time_offset {
            if dt != 0.0 {
                let cur_st = obj.get("st").and_then(Value::as_f64).unwrap_or(0.0);
                obj.insert("st".to_string(), json!(cur_st - dt));
            }
        }
    }

    // Solid layer (`ty == 1`)
    if ty == 1 {
        if let Some(sc) = obj.get("sc").and_then(Value::as_str).map(str::to_string) {
            if let Some(next_hex) =
                rewrite_color_for_slot(&sc, &nm, &nm, "fill", color_slots, ov)
            {
                obj.insert("sc".to_string(), Value::String(next_hex));
            }
        }
    }

    // Shape layer (`ty == 4`)
    if ty == 4 {
        if let Some(shapes) = obj.get_mut("shapes").and_then(Value::as_array_mut) {
            patch_shape_items(shapes, &nm, color_slots, ov);
        }
    }

    // Text layer (`ty == 5`)
    if ty == 5 {
        if let Some(kfs) = obj
            .get_mut("t")
            .and_then(|t| t.get_mut("d"))
            .and_then(|d| d.get_mut("k"))
            .and_then(Value::as_array_mut)
        {
            let matched = text_slots.iter().find(|slot| {
                matches_pattern(&nm, &slot.match_pat, Some(idx))
                    || kfs.iter().any(|kf| {
                        kf.get("s")
                            .and_then(|s| s.get("t"))
                            .and_then(Value::as_str)
                            .is_some_and(|t| matches_pattern(t, &slot.match_pat, None))
                    })
            });
            if let Some(slot) = matched {
                for kf in kfs.iter_mut() {
                    if let Some(s_obj) = kf.get_mut("s").and_then(Value::as_object_mut) {
                        s_obj.insert("t".to_string(), Value::String(slot.text.clone()));
                        if let Some(sz) = slot.size {
                            s_obj.insert("s".to_string(), json!(sz));
                        }
                        if let Some(ref col) = slot.color {
                            let [r, g, b, _] = parse_color_rgba01(col, [1.0, 1.0, 1.0, 1.0]);
                            s_obj.insert("fc".to_string(), json!([r, g, b]));
                        }
                    }
                }
            }
        }
    }
}

fn scale_animatable_vec(prop: &mut Value, factor: f64) {
    let Some(k) = prop.get_mut("k") else { return };
    if let Some(arr) = k.as_array_mut() {
        if arr.first().is_some_and(Value::is_object) {
            for kf in arr.iter_mut() {
                for key in ["s", "e"] {
                    if let Some(vec_arr) = kf.get_mut(key).and_then(Value::as_array_mut) {
                        for elem in vec_arr.iter_mut() {
                            if let Some(n) = elem.as_f64() {
                                *elem = json!(n * factor);
                            }
                        }
                    }
                }
            }
        } else {
            for elem in arr.iter_mut() {
                if let Some(n) = elem.as_f64() {
                    *elem = json!(n * factor);
                }
            }
        }
    }
}

fn offset_animatable_scalar(prop: &mut Value, delta: f64) {
    let Some(k) = prop.get_mut("k") else { return };
    if let Some(n) = k.as_f64() {
        *k = json!(n + delta);
    } else if let Some(arr) = k.as_array_mut() {
        for kf in arr.iter_mut() {
            for key in ["s", "e"] {
                if let Some(vec_arr) = kf.get_mut(key).and_then(Value::as_array_mut) {
                    for elem in vec_arr.iter_mut() {
                        if let Some(n) = elem.as_f64() {
                            *elem = json!(n + delta);
                        }
                    }
                }
            }
        }
    }
}

fn scale_animatable_scalar(prop: &mut Value, factor: f64) {
    let Some(k) = prop.get_mut("k") else { return };
    if let Some(n) = k.as_f64() {
        *k = json!(n * factor);
    } else if let Some(arr) = k.as_array_mut() {
        for kf in arr.iter_mut() {
            for key in ["s", "e"] {
                if let Some(vec_arr) = kf.get_mut(key).and_then(Value::as_array_mut) {
                    for elem in vec_arr.iter_mut() {
                        if let Some(n) = elem.as_f64() {
                            *elem = json!(n * factor);
                        }
                    }
                }
            }
        }
    }
}

fn load_external_or_preset_lottie(
    src: &str,
    entry_file: &str,
    opts: &LottieBakeOptions<'_>,
) -> Result<Option<Value>, String> {
    let trimmed = src.trim();
    if trimmed.is_empty() || trimmed == "procedural" {
        return Ok(None);
    }
    if trimmed.starts_with('{') {
        let parsed: Value = serde_json::from_str(trimmed)
            .map_err(|e| format!("invalid inline Lottie JSON: {e}"))?;
        return Ok(Some(parsed));
    }

    let clean_rel = trimmed.trim_start_matches("./").trim_start_matches('/');
    if Path::new(trimmed).components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) || Path::new(clean_rel).components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return Err(format!(
            "Invalid Lottie src `{src}`: path traversal or absolute paths are not allowed."
        ));
    }
    let preset_rel = format!("engines/lottie/animations/{clean_rel}.json");

    if let Some(extra) = opts.extra_files {
        for cand in [
            trimmed.to_string(),
            clean_rel.to_string(),
            format!("assets/{clean_rel}"),
            preset_rel.clone(),
        ] {
            if let Some(bytes) = extra.get(&cand) {
                return parse_lottie_bytes(&cand, bytes).map(Some);
            }
        }
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(parent) = Path::new(entry_file).parent() {
        if !parent.as_os_str().is_empty() && parent.is_dir() {
            search_dirs.push(parent.to_path_buf());
        }
    }
    if let Some(base) = opts.base_dir {
        search_dirs.push(base.to_path_buf());
        if let Some(p) = base.parent() {
            search_dirs.push(p.to_path_buf());
        }
    }

    for dir in &search_dirs {
        let candidates = [
            dir.join(clean_rel),
            dir.join("assets").join(clean_rel),
            dir.join("animations").join(format!("{clean_rel}.json")),
            dir.join(&preset_rel),
            dir.join("examples/paperclip").join(&preset_rel),
        ];
        for cand in candidates {
            if cand.is_file() {
                let bytes = std::fs::read(&cand)
                    .map_err(|e| format!("failed to read Lottie asset {}: {e}", cand.display()))?;
                return parse_lottie_bytes(&cand.to_string_lossy(), &bytes).map(Some);
            }
        }
    }

    Ok(None)
}

fn parse_lottie_bytes(path_hint: &str, bytes: &[u8]) -> Result<Value, String> {
    let lower = path_hint.to_ascii_lowercase();
    if lower.ends_with(".lottie") || lower.ends_with(".zip") || bytes.starts_with(b"PK\x03\x04") {
        return unpack_dotlottie_bytes(bytes);
    }
    let val: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("invalid Lottie JSON in `{path_hint}`: {e}"))?;
    if !val.get("layers").is_some_and(Value::is_array) {
        return Err(format!("`{path_hint}` is missing a Bodymovin `layers` array"));
    }
    Ok(val)
}

fn unpack_dotlottie_bytes(bytes: &[u8]) -> Result<Value, String> {
    let cursor = Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| format!("invalid .lottie ZIP archive: {e}"))?;
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("read .lottie entry {i}: {e}"))?;
        let name = file.name().to_string();
        if name.ends_with('/') || !name.to_ascii_lowercase().ends_with(".json") {
            continue;
        }
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)
            .map_err(|e| format!("inflate .lottie entry `{name}`: {e}"))?;
        entries.insert(name, buf);
    }
    if let Some(manifest_bytes) = entries.get("manifest.json") {
        if let Ok(manifest) = serde_json::from_slice::<Value>(manifest_bytes) {
            if let Some(anims) = manifest.get("animations").and_then(Value::as_array) {
                for anim in anims {
                    if let Some(id) = anim.get("id").and_then(Value::as_str) {
                        for cand in [
                            format!("animations/{id}.json"),
                            format!("a/{id}.json"),
                            format!("{id}.json"),
                        ] {
                            if let Some(buf) = entries.get(&cand) {
                                if let Ok(v) = serde_json::from_slice::<Value>(buf) {
                                    if v.get("layers").is_some_and(Value::is_array) {
                                        return Ok(v);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for (name, buf) in &entries {
        if name == "manifest.json" {
            continue;
        }
        if let Ok(v) = serde_json::from_slice::<Value>(buf) {
            if v.get("layers").is_some_and(Value::is_array) {
                return Ok(v);
            }
        }
    }
    Err("no valid Bodymovin animation JSON found in .lottie archive".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use paperclip::MemoryFileLoader;

    #[test]
    fn bakes_procedural_breathing_dot_with_resolved_tokens_and_color_slot() {
        let loader = MemoryFileLoader::default()
            .with_file(
                "tokens.pc",
                "public token accent = #52ffd8\npublic token halo = #a855f7\n",
            )
            .with_file(
                "breathing-dot.pc",
                r##"
target custom/lottie
import "./tokens.pc" as theme

public component BreathingDot {
  prop speed = 1.25
  render Lottie comp(
    src: "procedural",
    width: 128,
    height: 128,
    fps: 60,
    duration: 1.6,
    playing: true,
    speed: speed,
    loopMode: "loop"
  ) {
    Ring outer(x: 64, y: 64, width: 96, height: 96, stroke: var(theme.halo), strokeWidth: 6, motion: "draw")
    Ellipse core(x: 64, y: 64, width: 44, height: 44, fill: var(theme.accent), motion: "pulse", motionAmount: 1.2)
    Marker idle(name: "idle", start: 0, duration: 48)
    ColorSlot tint(match: "core", color: "#38bdf8", target: "fill")
  }
}
"##,
            );
        let graph = PcGraph::load("breathing-dot.pc", &loader).expect("load breathing-dot.pc");
        let baked = bake_lottie_json(&graph, &LottieBakeOptions::default()).expect("bake lottie");
        assert_eq!(baked.asset_stem, "breathing-dot");
        assert_eq!(baked.filename, "breathing-dot.json");
        assert_eq!(baked.json["v"], "5.12.2");
        assert_eq!(baked.json["w"], 128.0);
        assert_eq!(baked.json["h"], 128.0);
        assert_eq!(baked.json["fr"], 60.0);
        assert_eq!(baked.json["op"], 96.0);
        assert_eq!(baked.playback.speed, 1.25);
        assert_eq!(baked.playback.loop_mode, "loop");
        assert_eq!(baked.color_slots.len(), 1);
        assert_eq!(baked.color_slots[0].color, "#38bdf8");

        let layers = baked.json["layers"].as_array().expect("layers array");
        assert_eq!(layers.len(), 2);
        // Painter's order: later sibling (`core`) is at Lottie index 0 (topmost)
        assert_eq!(layers[0]["nm"], "core");
        assert_eq!(layers[1]["nm"], "outer");
        assert!(layers[0].get("_dwSourceId").is_none(), "no internal _dw fields");

        // ColorSlot `#38bdf8` baked into core Fill
        let core_items = layers[0]["shapes"][0]["it"].as_array().unwrap();
        let fill = core_items.iter().find(|it| it["ty"] == "fl").expect("fill");
        let c = fill["c"]["k"].as_array().unwrap();
        assert!((c[0].as_f64().unwrap() - 0x38 as f64 / 255.0).abs() < 0.01);
        assert!((c[1].as_f64().unwrap() - 0xbd as f64 / 255.0).abs() < 0.01);
        assert!((c[2].as_f64().unwrap() - 0xf8 as f64 / 255.0).abs() < 0.01);

        // Pulse keyframes on core scale (`a: 1`)
        assert_eq!(layers[0]["ks"]["s"]["a"], 1);
        // Trim path animation on outer ring (`ty: "tm"`)
        let outer_items = layers[1]["shapes"][0]["it"].as_array().unwrap();
        assert!(outer_items.iter().any(|it| it["ty"] == "tm"));

        // Marker preserved
        let markers = baked.json["markers"].as_array().unwrap();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0]["cm"], "idle");
    }

    #[test]
    fn bakes_real_example_vibe_badge_and_preset_scene() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let badge_pc = repo_root.join("examples/paperclip/engines/lottie/vibe-badge.pc");
        let badge_graph = PcGraph::load_fs(&badge_pc).expect("load vibe-badge.pc");
        let baked_badge = bake_lottie_json(
            &badge_graph,
            &LottieBakeOptions {
                base_dir: badge_pc.parent(),
                ..Default::default()
            },
        )
        .expect("bake vibe-badge");
        assert_eq!(baked_badge.asset_stem, "vibe-badge");
        assert_eq!(baked_badge.json["layers"].as_array().unwrap().len(), 7);
        assert_eq!(baked_badge.json["markers"].as_array().unwrap().len(), 3);

        let scene_pc = repo_root.join("examples/paperclip/engines/lottie/scene.pc");
        let scene_graph = PcGraph::load_fs(&scene_pc).expect("load scene.pc");
        let baked_scene = bake_lottie_json(
            &scene_graph,
            &LottieBakeOptions {
                base_dir: scene_pc.parent(),
                ..Default::default()
            },
        )
        .expect("bake preset scene.pc");
        assert_eq!(baked_scene.asset_stem, "scene");
        // Rocket-launch preset layers + 2 overlay declarative layers (Star + Text)
        assert!(baked_scene.json["layers"].as_array().unwrap().len() >= 3);
    }

    #[test]
    fn rejects_path_traversal_in_lottie_src() {
        let err = load_external_or_preset_lottie(
            "../../Cargo.toml",
            "scene.pc",
            &LottieBakeOptions::default(),
        )
        .expect_err("path traversal must be rejected");
        assert!(err.contains("path traversal"), "unexpected error: {err}");
    }
}
