use super::*;

pub(super) fn friendly_style_label(style_id: &str) -> String {
    match style_id {
        "brushwork-painting" => "Painterly Brushwork".to_string(),
        "brushwork-storyboard" => "Brushwork Storyboard".to_string(),
        "brushwork-abstract" => "3D Particle Sculpture".to_string(),
        "html-card" => "HTML / React Card".to_string(),
        "skin-currents" => "Currents Shader Study".to_string(),
        other => other.to_string(),
    }
}

pub(super) fn truncate_label(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "Designing…".to_string();
    }
    if trimmed.chars().count() > max_chars {
        let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{prefix}…")
    } else {
        trimmed.to_string()
    }
}

pub(super) fn prompt_mentions_target_style(prompt: &str) -> Option<String> {
    let lower = prompt.to_ascii_lowercase();
    if lower.contains("html")
        || lower.contains("react")
        || lower.contains("story card")
        || lower.contains("web card")
        || lower.contains("ui card")
    {
        return Some("html-card".to_string());
    }
    if lower.contains("currents")
        || lower.contains("wgsl")
        || lower.contains("shader")
        || lower.contains("gpu skin")
    {
        return Some("skin-currents".to_string());
    }
    if lower.contains("particle sculpture")
        || lower.contains("3d sculpture")
        || lower.contains("abstract sculpture")
        || lower.contains("galaxy")
        || lower.contains("nebula")
    {
        return Some("brushwork-abstract".to_string());
    }
    if lower.contains("storyboard") || lower.contains("multi-scene") {
        return Some("brushwork-storyboard".to_string());
    }
    if lower.contains("brushwork")
        || lower.contains("painterly")
        || lower.contains("watercolor")
        || lower.contains("3d buildings")
        || lower.contains("3d diorama")
    {
        return Some("brushwork-painting".to_string());
    }
    None
}

pub(super) fn prompt_requests_resynthesis(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let explicit = [
        "re-render",
        "rerender",
        "re render",
        "re-synthesize",
        "resynthesize",
        "from scratch",
        "start over",
        "from source",
        "from the source",
        "from my source",
        "from the original",
        "rebuild",
        "regenerate",
        "change direction",
        "new direction",
        "different direction",
        "try a different",
        "switch to",
        "turn this into",
        "convert to",
        "convert this",
    ];
    explicit.iter().any(|kw| lower.contains(kw)) || prompt_mentions_target_style(&lower).is_some()
}

pub(super) fn is_param_locked(param_key: &str, locked: &[String]) -> bool {
    let bare = param_key.rsplit('.').next().unwrap_or(param_key);
    locked.iter().any(|l| {
        l == param_key || l == bare || l.rsplit('.').next().unwrap_or(l) == bare
    })
}

pub(super) fn contains_word_or_phrase(lower: &str, needle: &str) -> bool {
    let bytes = lower.as_bytes();
    let nbytes = needle.as_bytes();
    if nbytes.is_empty() || nbytes.len() > bytes.len() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = lower[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let end = abs + nbytes.len();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

pub(super) fn prompt_is_pure_dial_tweak(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let dial_words = [
        "slower",
        "faster",
        "speed",
        "bigger dots",
        "smaller dots",
        "dot size",
        "stroke width",
        "pause",
        "freeze",
        "brighter",
        "darker",
        "more glow",
        "less glow",
    ];
    dial_words.iter().any(|w| contains_word_or_phrase(&lower, w))
        && !prompt_requests_illustration_refinement(prompt)
}

pub(super) fn prompt_requests_illustration_refinement(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    let exact_words = [
        "dreamscape",
        "oil painting",
        "storybook",
        "gouache",
        "minimal",
        "dotwork",
        "dress up",
        "keep my",
        "no face",
        "without a face",
        "ghibli",
        "anime",
        "cartoon",
        "realistic",
        "ink",
        "sketch",
        "doodle",
        "stick",
        "style",
        "vibe",
        "mood",
        "paint",
        "draw",
        "reimagine",
        "tree",
        "river",
        "mountain",
        "background",
        "world",
        "character",
        "night",
        "sunset",
        "rain",
    ];
    exact_words.iter().any(|kw| contains_word_or_phrase(&lower, kw))
        || lower.contains("illustrat")
}

pub(super) fn normalize_engine_path(raw: &str) -> Result<String, String> {
    let trimmed = raw
        .trim()
        .trim_start_matches('/')
        .trim_start_matches("./")
        .trim_start_matches("engines/");
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(format!("invalid engine path \"{raw}\""));
    }
    Ok(trimmed.to_string())
}

pub(super) fn session_engine_registry(
    engine_files: &BTreeMap<String, String>,
) -> paperclip::engine::EngineRegistry {
    let mut reg = dotwork_paperclip::dotwork_engine_registry();
    for (path, content) in engine_files {
        if path.ends_with("schema.json") {
            let _ = reg.register_json_schema(content);
        }
    }
    reg
}

pub(super) fn slug_stem(title: &str) -> String {
    let s: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "artwork".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn load_or_compile_source(path: &Path) -> Result<PackedBundle, String> {
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("dotwork") {
        return PackedBundle::read_file(path).map_err(|e| e.to_string());
    }
    if path.is_file() && path.extension().and_then(OsStr::to_str) == Some("pc") {
        let graph = paperclip::PcGraph::load_fs(path)?;
        let skin = dotwork_paperclip::lower_skin(&graph, None)?;
        let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let (virtual_skin, remapped) =
            dotwork_paperclip::prepare_virtual_skin_entries(&dir, &skin);
        let skin_json = serde_json::to_vec_pretty(&virtual_skin)
            .map_err(|e| format!("serialize lowered .pc skin: {e}"))?;
        let virtual_skin_path = dir.join(SKIN_FILE);
        let spices = discover_spices(&dir);
        let options = BuildOptions {
            platforms: vec![Platform::Web, Platform::Ios],
            ..BuildOptions::default()
        };
        let read = |p: &Path| {
            if p == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target = remapped.get(p).map(PathBuf::as_path).unwrap_or(p);
                std::fs::read(target).map_err(|e| ExportError::Io {
                    path: target.to_path_buf(),
                    message: e.to_string(),
                })
            }
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        return Ok(packed);
    }
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let spices = discover_spices(&dir);
    let options = BuildOptions {
        platforms: vec![Platform::Web, Platform::Ios],
        ..BuildOptions::default()
    };
    if dir.join(SKIN_FILE).is_file() {
        let read = |p: &Path| {
            std::fs::read(p).map_err(|e| ExportError::Io { path: p.to_path_buf(), message: e.to_string() })
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &Remix::default(),
            Runners::new(),
        )
        .map_err(|e| e.to_string())?;
        Ok(packed)
    } else {
        let (packed, _) = bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new())
            .map_err(|e| e.to_string())?;
        Ok(packed)
    }
}

pub(super) fn discover_spices(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("libs/spices");
        if candidate.is_dir() {
            return Some(candidate);
        }
        let sibling = dir.join("spices");
        if sibling.is_dir() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

pub(super) fn design_from_dotwork_bytes(
    bytes: &[u8],
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let limits = ReadLimits {
        max_entry_bytes: 64 << 20,
        max_total_bytes: 256 << 20,
        ..ReadLimits::default()
    };
    let packed = PackedBundle::from_bytes(bytes, None, limits)
        .map_err(|e| format!("invalid .dotwork bundle: {e}"))?;
    design_from_packed(packed, fallback_id, fallback_name)
}

pub(super) fn sweet_from_param(spec: &ParamSpec) -> Option<Vec<Value>> {
    let press = spec.press.as_ref()?;
    match press.policy {
        PressKind::SweetRange => match (press.min, press.max) {
            (Some(lo), Some(hi)) => Some(vec![json!(lo), json!(hi)]),
            _ => None,
        },
        PressKind::SweetPalette => press
            .colors
            .as_ref()
            .map(|c| c.iter().cloned().map(Value::String).collect()),
        PressKind::SweetOptions => press
            .options
            .as_ref()
            .map(|o| o.iter().cloned().map(Value::String).collect()),
        _ => None,
    }
}

pub(super) fn design_from_packed(
    packed: PackedBundle,
    fallback_id: Option<&str>,
    fallback_name: Option<&str>,
) -> Result<SessionDesign, String> {
    let bundle = &packed.bundle;
    let recipe = bundle
        .skin
        .recipe
        .as_ref()
        .or_else(|| bundle.skin.unknown.get(RECIPE_KEY))
        .and_then(|v| Skin::from_value(v.clone()).ok());
    let name = fallback_name
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.name.clone()))
        .or_else(|| bundle.skin.modules.values().next().map(|m| m.name.clone()))
        .unwrap_or_else(|| "Dotwork Design".to_string());
    let id = fallback_id
        .map(str::to_string)
        .or_else(|| recipe.as_ref().map(|s| s.id.clone()))
        .or_else(|| bundle.skin.modules.keys().next().cloned())
        .unwrap_or_else(|| "design".to_string());

    let doc = &bundle.skin.document;
    let public = &doc.interface;
    let find_param = |node_id: &str, param_id: &str| -> Option<&ParamSpec> {
        let node = doc.nodes.iter().find(|n| n.id == node_id)?;
        let module = bundle.skin.modules.get(&node.module)?;
        module.params.iter().find(|p| p.id == param_id)
    };

    let params_meta: Vec<Value> = public
        .params
        .iter()
        .filter_map(|p| {
            let spec = find_param(&p.target.node, &p.target.param)?;
            Some(json!({
                "id": p.id,
                "label": p.label.as_deref().or(spec.label.as_deref()),
                "group": spec.group,
                "kind": spec.kind.as_str(),
                "default": spec.default,
                "min": spec.min,
                "max": spec.max,
                "step": spec.step,
                "sweet": sweet_from_param(spec),
                "options": spec.options,
                "hidden": spec.hidden,
            }))
        })
        .collect();

    let mut default_roles = BTreeMap::new();
    let roles_meta: Vec<Value> = public
        .roles
        .iter()
        .map(|r| {
            if let Some(hex) = bundle.config.roles.get(&r.role) {
                default_roles.insert(r.role.clone(), hex.clone());
            } else if let Some(first) = r.targets.first() {
                if let Some(hex) = find_param(&first.node, &first.param).and_then(|s| s.default.as_str()) {
                    default_roles.insert(r.role.clone(), hex.to_string());
                }
            }
            json!({ "role": r.role })
        })
        .collect();

    let slots_meta: Vec<Value> = public
        .slots
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label, "kind": s.kind.as_str() }))
        .collect();
    let cues_meta: Vec<Value> = public
        .cues
        .iter()
        .map(|c| json!({ "id": c.id, "label": c.label }))
        .collect();
    let drivers_meta: Vec<Value> = public
        .drivers
        .iter()
        .map(|d| json!({ "id": d.id, "label": d.label, "kind": d.kind }))
        .collect();
    let scenes_meta: Vec<Value> = doc
        .scenes
        .iter()
        .map(|s| json!({ "id": s.id, "label": s.label }))
        .collect();

    let mut triggers = Vec::new();
    for s in &doc.scenes {
        triggers.push(TriggerInfo {
            id: s.id.clone(),
            label: s.label.clone().unwrap_or_else(|| s.id.clone()),
            kind: "scene".to_string(),
        });
    }
    for c in &public.cues {
        triggers.push(TriggerInfo {
            id: c.id.clone(),
            label: c.label.clone().unwrap_or_else(|| c.id.clone()),
            kind: "cue".to_string(),
        });
    }

    let interface = json!({
        "runtimeClass": bundle.runtime_class.as_str(),
        "skinHash": bundle.skin_hash,
        "params": params_meta,
        "roles": roles_meta,
        "slots": slots_meta,
        "scenes": scenes_meta,
        "drivers": drivers_meta,
        "cues": cues_meta,
    });

    let bundle_json = packed
        .to_json()
        .map_err(|e| format!("serialize playable bundle JSON: {e}"))?;
    let active_trigger = bundle
        .config
        .scene
        .clone()
        .or_else(|| doc.scenes.first().map(|s| s.id.clone()));

    let mut initial_params = Map::new();
    for p in &public.params {
        if let Some(val) = bundle
            .config
            .params
            .get(&p.target.node)
            .and_then(|m| m.get(&p.target.param))
        {
            initial_params.insert(p.id.clone(), val.clone());
        }
    }

    Ok(SessionDesign {
        id,
        name,
        skin_hash: Some(bundle.skin_hash.clone()),
        params: initial_params,
        roles: bundle.config.roles.clone(),
        scene: bundle.config.scene.clone(),
        drivers: BTreeMap::new(),
        slot_assets: BTreeMap::new(),
        triggers,
        active_trigger,
        packed,
        bundle_json,
        interface,
        default_roles,
    })
}

pub(super) fn collect_ns_tokens(
    prefix: &str,
    namespaces: &[paperclip::NamespaceDecl],
    file_tokens: &mut Map<String, Value>,
    all_tokens: &mut Map<String, Value>,
) {
    for ns in namespaces {
        let next_prefix = if prefix.is_empty() {
            ns.name.clone()
        } else {
            format!("{prefix}.{}", ns.name)
        };
        for tok in &ns.tokens {
            let key = format!("{next_prefix}.{}", tok.name);
            let val = paperclip::expr_to_json_value(&tok.value);
            file_tokens.insert(key.clone(), val.clone());
            all_tokens.insert(key, val);
        }
        collect_ns_tokens(&next_prefix, &ns.namespaces, file_tokens, all_tokens);
    }
}

pub(super) fn json_value_to_pc_expr(v: &Value) -> paperclip::Expr {
    match v {
        Value::Null => paperclip::Expr::Keyword("none".to_string()),
        Value::Bool(b) => paperclip::Expr::Bool(*b),
        Value::Number(n) => paperclip::Expr::Number(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => {
            if s.starts_with('#') && (s.len() == 4 || s.len() == 7 || s.len() == 9) {
                paperclip::Expr::HexColor(s.clone())
            } else {
                paperclip::Expr::Str(s.clone())
            }
        }
        Value::Array(arr) => {
            paperclip::Expr::List(arr.iter().map(json_value_to_pc_expr).collect())
        }
        Value::Object(map) => paperclip::Expr::Map(
            map.iter()
                .map(|(k, val)| (k.clone(), json_value_to_pc_expr(val)))
                .collect(),
        ),
    }
}

