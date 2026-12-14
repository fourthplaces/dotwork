//! Named transition declarations and per-hold/per-entity `Enter / Change / Exit` phase lowering.

use dotwork_runtime::schema::book::{
    ChangeTransition, NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};
use serde_json::{Map, Value};

use paperclip::ast::*;
use paperclip::semantic::PcGraph;

use super::{expr_to_json_value, expr_to_seconds};

pub(super) fn transition_canonical_key(tr: &NamedTransitionDecl) -> String {
    tr.doc
        .as_ref()
        .and_then(|d| d.string_annotation("id"))
        .unwrap_or_else(|| tr.name.clone())
}

pub(super) fn lower_named_transition(graph: &PcGraph, file: &str, tr: &NamedTransitionDecl) -> Value {
    let mut map = Map::new();
    for d in &tr.props {
        let resolved = graph.resolve_expr(file, &d.value);
        map.insert(d.name.clone(), timed_prop_json(&d.name, &resolved));
    }
    Value::Object(map)
}

/// A transition, part (`Flow`, `Arrow`, `Bone`/`Swing`), `Effect` or `Scene` prop as JSON. Only
/// the timing fields `duration` and `delay` change: their measurements lower to numeric seconds
/// (`400ms` -> 0.4, `3.8s` -> 3.8) exactly as phase overrides do. Plain numbers and every other
/// prop stay as written.
pub(super) fn timed_prop_json(name: &str, value: &Expr) -> Value {
    match (name, value) {
        ("duration" | "delay", Expr::Measurement { .. }) => {
            expr_to_seconds(value).map_or_else(|| expr_to_json_value(value), Value::from)
        }
        _ => expr_to_json_value(value),
    }
}

/// A hold's `enter:` / `exit:` / `change:` arg: a named preset reference (through any import
/// alias) lowers like the preset itself; inline `{ duration: 400ms }` timings become seconds.
pub(super) fn hold_transition_json(graph: &PcGraph, file: &str, raw: &Expr, resolved: &Expr) -> Value {
    if let Expr::Reference(path) = raw {
        if let Some((tr_file, tr)) = graph.resolve_transition(file, path) {
            return lower_named_transition(graph, &tr_file, tr);
        }
    }
    if let Expr::Map(entries) = resolved {
        let mut map = Map::new();
        for (k, v) in entries {
            map.insert(k.clone(), timed_prop_json(k, v));
        }
        return Value::Object(map);
    }
    expr_to_json_value(resolved)
}

pub(super) fn resolve_transition_arg(
    graph: &PcGraph,
    file: &str,
    expr: &Expr,
) -> Option<(String, Option<Value>)> {
    match expr {
        Expr::Reference(path) => {
            if let Some((tr_file, tr)) = graph.resolve_transition(file, path) {
                Some((
                    transition_canonical_key(tr),
                    Some(lower_named_transition(graph, &tr_file, tr)),
                ))
            } else {
                path.segments.last().map(|s| (s.clone(), None))
            }
        }
        Expr::Keyword(word) => {
            let single = RefPath::single(word.as_str());
            if let Some((tr_file, tr)) = graph.resolve_transition(file, &single) {
                Some((
                    transition_canonical_key(tr),
                    Some(lower_named_transition(graph, &tr_file, tr)),
                ))
            } else {
                Some((word.clone(), None))
            }
        }
        Expr::Str(s) => Some((s.clone(), None)),
        _ => None,
    }
}

/// Lower ordered `(file, decl)` pairs (inherited preset props first, local overrides last) into a
/// phase override; each value resolves in the file that declared it.
pub(super) fn parse_phase_from_decls(
    graph: &PcGraph,
    decls: &[(&str, &Decl)],
) -> Option<PhaseTransitionOverride> {
    let mut kind = PhaseTransitionKind::Inherit;
    let mut wind_mode = None;
    let mut duration = None;
    let mut delay = None;
    for &(file, d) in decls {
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

pub(super) fn build_node_transition_config(props: &[(String, Value)]) -> NodeTransitionConfig {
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

pub(super) fn value_to_phase_override(v: &Value) -> Option<PhaseTransitionOverride> {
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
