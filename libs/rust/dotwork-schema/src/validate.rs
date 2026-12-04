//! Mistakes in a look that would otherwise surface later as odd dial behaviour or a shader that won't
//! compile (`LookValidator.swift`), and `look.check` (`LookCheck` in `Commands.swift`): every problem
//! is one plain sentence, word for word the macOS app's.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use crate::graph::{GraphSpec, GRAPH_FILE};
use crate::json::{compact_text, format_number};
use crate::look::{DialSpec, DialType, InputKind, InputSpec, LayerSpec, Look, OutputKind, SizePreset, LOOK_FILE};
use crate::parse::{parse_hex, trim_spaces, CompareOp, Condition, ConditionValue, Curve};

/// `LookValidator`.
pub struct LookValidator;

impl LookValidator {
    /// The look's problems, then its node view's when it has one.
    pub fn problems(look: &Look, graph: Option<&GraphSpec>) -> Vec<String> {
        let mut out = look_problems(look);
        if let Some(graph) = graph {
            out.extend(LookValidator::graph_problems(graph, look));
        }
        out
    }

    /// Mistakes in `graph.json`: dials the look doesn't have, a dial on two nodes, wires to nowhere.
    pub fn graph_problems(graph: &GraphSpec, look: &Look) -> Vec<String> {
        let mut out = duplicates(graph.nodes.iter().map(|node| node.id.as_str()), "Graph node id");
        let dial_ids: BTreeSet<&str> = look.dials.iter().map(|dial| dial.id.as_str()).collect();
        let node_ids: BTreeSet<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut placed: BTreeMap<&str, &str> = BTreeMap::new();
        for node in &graph.nodes {
            let name = format!("Graph node \"{}\"", node.id);
            for dial in &node.dials {
                if !dial_ids.contains(dial.as_str()) {
                    out.push(format!("{name} shows \"{dial}\", which isn't a dial."));
                } else if let Some(first) = placed.get(dial.as_str()) {
                    if *first != node.id {
                        out.push(format!(
                            "Dial \"{dial}\" is on two graph nodes, \"{first}\" and \"{}\"; it can be on one.",
                            node.id
                        ));
                    }
                } else {
                    placed.insert(dial, &node.id);
                }
            }
            if let Some(position) = &node.position {
                if position.len() != 2 {
                    let shown = Value::Array(position.iter().map(|n| Value::from(*n)).collect());
                    out.push(format!("{name} has position {}; use [x, y].", compact_text(&shown)));
                }
            }
        }
        for wire in &graph.wires {
            let missing: BTreeSet<&str> =
                [wire.from.as_str(), wire.to.as_str()].into_iter().filter(|end| !node_ids.contains(end)).collect();
            for end in missing {
                out.push(format!("Graph wire from \"{}\" to \"{}\": there's no node \"{end}\".", wire.from, wire.to));
            }
        }
        out
    }

    /// Words that can't name a field in the generated Metal struct: each fails as `float4 <word>;`
    /// with the Metal compiler on macOS 26, where type names like `uint` or `texture` don't.
    pub const METAL_RESERVED: &'static [&'static str] = &[
        // Types and Metal address spaces and stages
        "bool", "char", "short", "int", "long", "half", "bfloat", "float", "double", "void", "wchar_t",
        "char16_t", "char32_t", "device", "constant", "thread", "threadgroup", "threadgroup_imageblock",
        "ray_data", "object_data", "kernel", "vertex", "fragment",
        // C++ keywords and alternative tokens
        "alignas", "alignof", "and", "and_eq", "asm", "auto", "bitand", "bitor", "break", "case", "catch",
        "class", "compl", "const", "const_cast", "constexpr", "continue", "decltype", "default", "delete", "do",
        "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "for", "friend", "goto", "if",
        "inline", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator", "or",
        "or_eq", "private", "protected", "public", "register", "reinterpret_cast", "return", "signed", "sizeof",
        "static", "static_assert", "static_cast", "struct", "switch", "template", "this", "thread_local",
        "throw", "true", "try", "typedef", "typeid", "typename", "union", "unsigned", "using", "virtual",
        "volatile", "while", "xor", "xor_eq",
    ];

    /// Macros from metal_stdlib that break the struct as a field name, found by compiling each
    /// `#define` in the Metal headers on macOS 26 as `float4 <name>;`.
    pub const METAL_MACROS: &'static [&'static str] = &[
        "BFLT_DECIMAL_DIG", "BFLT_DIG", "BFLT_EPSILON", "BFLT_MANT_DIG", "BFLT_MAX", "BFLT_MAX_10_EXP", "BFLT_MAX_EXP",
        "BFLT_MIN", "BFLT_MIN_10_EXP", "BFLT_MIN_EXP", "BFLT_RADIX", "CHAR_BIT", "CHAR_MAX", "CHAR_MIN",
        "FLT_DECIMAL_DIG", "FLT_DIG", "FLT_EPSILON", "FLT_MANT_DIG", "FLT_MAX", "FLT_MAX_10_EXP", "FLT_MAX_EXP",
        "FLT_MIN", "FLT_MIN_10_EXP", "FLT_MIN_EXP", "FLT_RADIX", "FP_ILOGB0", "FP_ILOGBNAN",
        "HALF_DECIMAL_DIG", "HALF_DIG", "HALF_EPSILON", "HALF_MANT_DIG", "HALF_MAX", "HALF_MAX_10_EXP", "HALF_MAX_EXP",
        "HALF_MIN", "HALF_MIN_10_EXP", "HALF_MIN_EXP", "HALF_RADIX", "HUGE_VALBF", "HUGE_VALF", "HUGE_VALH",
        "INFINITY", "INT_MAX", "INT_MIN", "LONG_MAX", "LONG_MIN", "MAXBFLOAT", "MAXFLOAT", "MAXHALF",
        "METAL_ASM", "METAL_CONST", "METAL_EXPLICIT", "METAL_FUNC", "METAL_IMPLICIT", "METAL_INTERNAL",
        "METAL_MAYBE_UNDEF", "METAL_NON_NULL_RETURN", "METAL_NOTHROW", "METAL_PURE",
        "M_1_PI_BF", "M_1_PI_F", "M_1_PI_H", "M_2_PI_BF", "M_2_PI_F", "M_2_PI_H", "M_2_SQRTPI_BF", "M_2_SQRTPI_F",
        "M_2_SQRTPI_H", "M_E_BF", "M_E_F", "M_E_H", "M_LN10_BF", "M_LN10_F", "M_LN10_H", "M_LN2_BF", "M_LN2_F",
        "M_LN2_H", "M_LOG10E_BF", "M_LOG10E_F", "M_LOG10E_H", "M_LOG2E_BF", "M_LOG2E_F", "M_LOG2E_H",
        "M_PI_2_BF", "M_PI_2_F", "M_PI_2_H", "M_PI_4_BF", "M_PI_4_F", "M_PI_4_H", "M_PI_BF", "M_PI_F", "M_PI_H",
        "M_SQRT1_2_BF", "M_SQRT1_2_F", "M_SQRT1_2_H", "M_SQRT2_BF", "M_SQRT2_F", "M_SQRT2_H", "NAN",
        "SCHAR_MAX", "SCHAR_MIN", "SHRT_MAX", "SHRT_MIN", "UCHAR_MAX", "UINT_MAX", "ULONG_MAX", "USHRT_MAX",
        "__COUNTER__", "__DATE__", "__FILE__", "__LINE__", "__METAL__", "__METAL_VERSION__", "__TIME__", "__cplusplus",
    ];
}

fn look_problems(look: &Look) -> Vec<String> {
    let mut out = duplicates(look.dials.iter().map(|dial| dial.id.as_str()), "Dial id");
    for dial in &look.dials {
        out.extend(identifier_problems(&dial.id));
        out.extend(dial_problems(dial));
    }

    if look.outputs.is_empty() {
        out.push("The look has no outputs, so no canvas can draw it.".to_string());
    }
    for output in &look.outputs {
        if trim_spaces(&output.entry).is_empty() {
            out.push(format!("The {} output has no entry file.", output.kind.as_str()));
        }
    }
    for kind in OutputKind::ALL {
        let count = look.outputs.iter().filter(|output| output.kind == kind).count();
        if count > 1 {
            out.push(format!("The look has {count} {} outputs; a canvas only ever uses the first.", kind.as_str()));
        }
    }
    for id in look.sizes.iter().flatten() {
        if SizePreset::named(id).is_none() {
            let presets: Vec<&str> = SizePreset::ALL.iter().map(|preset| preset.id).collect();
            out.push(format!("Size \"{id}\" isn't a size preset; use {}.", presets.join(", ")));
        }
    }
    out.extend(state_problems(look));
    out
}

/// Dial ids become field names in Metal and keys in JS: ASCII letters, digits and `_`, not starting with a digit.
fn identifier_problems(id: &str) -> Vec<String> {
    let valid = !id.is_empty()
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !id.starts_with(|c: char| c.is_ascii_digit());
    if !valid {
        return vec![format!(
            "Dial id \"{id}\" isn't a valid identifier: use letters, digits and _, and don't start with a digit."
        )];
    }
    if LookValidator::METAL_RESERVED.contains(&id) {
        return vec![format!("Dial id \"{id}\" is a Metal keyword, so the generated FlatDials struct won't compile. Rename it.")];
    }
    if LookValidator::METAL_MACROS.contains(&id) {
        return vec![format!("Dial id \"{id}\" is a Metal macro, so the generated FlatDials struct won't compile. Rename it.")];
    }
    if id == "float4" {
        return vec![
            "Dial id \"float4\" is the type of every FlatDials field, so the struct won't compile once another dial follows it. Rename it."
                .to_string(),
        ];
    }
    Vec::new()
}

fn dial_problems(dial: &DialSpec) -> Vec<String> {
    let name = format!("Dial \"{}\"", dial.id);
    let mut out = Vec::new();
    let value = &dial.default;
    let sweet: &[Value] = dial.sweet.as_deref().unwrap_or(&[]);
    match dial.kind {
        DialType::Number => {
            if let (Some(lo), Some(hi)) = (dial.min, dial.max) {
                if lo > hi {
                    out.push(format!("{name}: min {} is above max {}.", format_number(lo), format_number(hi)));
                }
            }
            if let Some(step) = dial.step {
                if !(step > 0.0 && step.is_finite()) {
                    out.push(format!("{name}: step {} should be above 0.", format_number(step)));
                }
            }
            match value.as_f64() {
                Some(n) => out.extend(range_problems(&name, &format!("default {}", format_number(n)), n, dial)),
                None => out.push(format!("{name}: default {} should be a number.", compact_text(value))),
            }
            if dial.sweet.is_some() {
                let ends: Vec<f64> = sweet.iter().filter_map(Value::as_f64).collect();
                if sweet.len() != 2 || ends.len() != 2 {
                    out.push(format!(
                        "{name}: sweet should be [low, high], not {}.",
                        compact_text(&Value::Array(sweet.to_vec()))
                    ));
                } else if ends[0] > ends[1] {
                    out.push(format!(
                        "{name}: sweet spot [{}, {}] runs high to low.",
                        format_number(ends[0]),
                        format_number(ends[1])
                    ));
                } else {
                    let label = format!("sweet spot [{}, {}]", format_number(ends[0]), format_number(ends[1]));
                    if let Some(lo) = dial.min {
                        if ends[0] < lo {
                            out.push(format!("{name}: {label} goes below min {}.", format_number(lo)));
                        }
                    }
                    if let Some(hi) = dial.max {
                        if ends[1] > hi {
                            out.push(format!("{name}: {label} goes past max {}.", format_number(hi)));
                        }
                    }
                }
            }
        }
        DialType::Color => {
            if !is_color(value) {
                out.push(format!(
                    "{name}: default {} isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
                    compact_text(value)
                ));
            }
            for entry in sweet.iter().filter(|entry| !is_color(entry)) {
                out.push(format!(
                    "{name}: sweet colour {} isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
                    compact_text(entry)
                ));
            }
        }
        DialType::Bool => {
            if value.as_bool().is_none() {
                out.push(format!("{name}: default {} should be true or false.", compact_text(value)));
            }
        }
        DialType::Choice => {
            let options: &[String] = dial.options.as_deref().unwrap_or(&[]);
            if options.is_empty() {
                out.push(format!("{name} is a choice with no options."));
            } else {
                let list = options.join(", ");
                match value.as_str() {
                    Some(text) => {
                        if !options.iter().any(|option| option == text) {
                            out.push(format!("{name}: default \"{text}\" isn't one of its options ({list})."));
                        }
                    }
                    None => out.push(format!(
                        "{name}: default {} should be one of its options ({list}).",
                        compact_text(value)
                    )),
                }
                for entry in sweet {
                    let known = entry.as_str().is_some_and(|text| options.iter().any(|option| option == text));
                    if !known {
                        out.push(format!(
                            "{name}: sweet option {} isn't one of its options ({list}).",
                            compact_text(entry)
                        ));
                    }
                }
            }
        }
        DialType::Seed => {
            if value.as_str().is_none() {
                out.push(format!("{name}: default {} should be a string, like \"a1\".", compact_text(value)));
            }
        }
    }
    out
}

fn range_problems(name: &str, label: &str, n: f64, dial: &DialSpec) -> Vec<String> {
    if let Some(lo) = dial.min {
        if n < lo {
            return vec![format!("{name}: {label} is below min {}.", format_number(lo))];
        }
    }
    if let Some(hi) = dial.max {
        if n > hi {
            return vec![format!("{name}: {label} is above max {}.", format_number(hi))];
        }
    }
    Vec::new()
}

fn is_color(value: &Value) -> bool {
    value.as_str().is_some_and(|text| text.starts_with('#') && parse_hex(text).is_some())
}

fn duplicates<'a>(ids: impl IntoIterator<Item = &'a str>, kind: &str) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(id, count)| format!("{kind} \"{id}\" is used {count} times; ids must be unique."))
        .collect()
}

fn on_layer(layer: &str) -> String {
    if layer.is_empty() {
        "has no layer".to_string()
    } else {
        format!("is on layer \"{layer}\"")
    }
}

/// Mistakes the state machine would otherwise skip without a word: names that point nowhere, dials
/// claimed twice, values a layer can't set, curves and conditions it can't read.
fn state_problems(look: &Look) -> Vec<String> {
    let mut out = Vec::new();
    let mut dials: BTreeMap<&str, &DialSpec> = BTreeMap::new();
    for dial in &look.dials {
        dials.entry(dial.id.as_str()).or_insert(dial);
    }
    let inputs: &[InputSpec] = look.inputs.as_deref().unwrap_or(&[]);
    let mut input_by_id: BTreeMap<&str, &InputSpec> = BTreeMap::new();
    for input in inputs {
        input_by_id.entry(input.id.as_str()).or_insert(input);
    }
    let layers: &[LayerSpec] = look.layers.as_deref().unwrap_or(&[]);
    let mut layer_by_id: BTreeMap<&str, &LayerSpec> = BTreeMap::new();
    for layer in layers {
        layer_by_id.entry(layer.id.as_str()).or_insert(layer);
    }
    let states = look.states.as_deref().unwrap_or(&[]);
    let mut state_layer: BTreeMap<&str, &str> = BTreeMap::new();
    for state in states {
        state_layer.entry(state.id.as_str()).or_insert(state.layer.as_deref().unwrap_or(""));
    }

    out.extend(duplicates(inputs.iter().map(|input| input.id.as_str()), "Input id"));
    out.extend(duplicates(layers.iter().map(|layer| layer.id.as_str()), "Layer id"));
    out.extend(duplicates(states.iter().map(|state| state.id.as_str()), "State id"));

    for input in inputs {
        let name = format!("Input \"{}\"", input.id);
        if let InputKind::Other(_) = input.kind {
            out.push(format!("{name} has kind \"{}\"; use {}.", input.kind, InputKind::KNOWN.join(", ")));
        }
        if input.kind == InputKind::Choice && input.options.as_ref().map_or(true, Vec::is_empty) {
            out.push(format!("{name} is a choice with no options."));
        }
        if let (Some(lo), Some(hi)) = (input.min, input.max) {
            if lo > hi {
                out.push(format!("{name}: min {} is above max {}.", format_number(lo), format_number(hi)));
            }
        }
    }

    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for layer in layers {
        let name = format!("Layer \"{}\"", layer.id);
        for dial in &layer.dials {
            if !dials.contains_key(dial.as_str()) {
                out.push(format!("{name} owns \"{dial}\", which isn't a dial."));
                continue;
            }
            match owner.get(dial.as_str()) {
                Some(first) if *first != layer.id => out.push(format!(
                    "Dial \"{dial}\" is owned by two layers, \"{first}\" and \"{}\"; it can belong to one.",
                    layer.id
                )),
                _ => {
                    owner.insert(dial, &layer.id);
                }
            }
        }
        if let Some(initial) = &layer.initial {
            match state_layer.get(initial.as_str()) {
                None => out.push(format!("{name} starts in \"{initial}\", which isn't a state.")),
                Some(on) if *on != layer.id => {
                    out.push(format!("{name} starts in \"{initial}\", but that state {}.", on_layer(on)))
                }
                _ => {}
            }
        }
        if let Some(blend) = &layer.blend {
            match input_by_id.get(blend.input.as_str()) {
                Some(input) => {
                    if input.kind != InputKind::Number {
                        out.push(format!(
                            "{name} blends on input \"{}\", which is a {}, not a number.",
                            blend.input, input.kind
                        ));
                    }
                }
                None => out.push(format!("{name} blends on input \"{}\", which isn't declared in inputs.", blend.input)),
            }
            for stop in &blend.stops {
                let parsed = match stop.as_slice() {
                    [at, state] => at.as_f64().zip(state.as_str()),
                    _ => None,
                };
                let Some((at, state)) = parsed else {
                    out.push(format!(
                        "{name} has a blend stop {}; use [position, \"state\"].",
                        compact_text(&Value::Array(stop.clone()))
                    ));
                    continue;
                };
                match state_layer.get(state) {
                    None => out.push(format!(
                        "{name} has a blend stop at {} for \"{state}\", which isn't a state.",
                        format_number(at)
                    )),
                    Some(on) if *on != layer.id => out.push(format!(
                        "{name} has a blend stop at {} for \"{state}\", but that state {}.",
                        format_number(at),
                        on_layer(on)
                    )),
                    _ => {}
                }
            }
        }
    }

    for state in states {
        let name = format!("State \"{}\"", state.id);
        let layer = state.layer.as_deref().unwrap_or("");
        if !layer.is_empty() && !layer_by_id.contains_key(layer) {
            out.push(format!("{name} is on layer \"{layer}\", which isn't declared in layers."));
            continue;
        }
        for (id, value) in &state.values {
            let Some(dial) = dials.get(id.as_str()) else {
                out.push(format!("{name} sets \"{id}\", which isn't a dial."));
                continue;
            };
            let dial_layer = owner.get(id.as_str()).copied().unwrap_or("");
            if dial_layer != layer {
                if dial_layer.is_empty() {
                    out.push(format!("{name} {} but sets \"{id}\", which that layer doesn't own.", on_layer(layer)));
                } else {
                    out.push(format!(
                        "{name} {} but sets \"{id}\", which layer \"{dial_layer}\" owns.",
                        on_layer(layer)
                    ));
                }
            }
            if let Some(wrong) = type_problem(value, dial) {
                out.push(format!("{name} sets \"{id}\" to {}, {wrong}.", compact_text(value)));
            }
        }
    }

    for transition in look.transitions.as_deref().unwrap_or(&[]) {
        let name = format!("Transition from \"{}\" to \"{}\"", transition.from, transition.to);
        if let Some(layer) = &transition.layer {
            if !layer_by_id.contains_key(layer.as_str()) {
                out.push(format!("{name} is on layer \"{layer}\", which isn't declared in layers."));
                continue;
            }
        }
        let layer: &str = match &transition.layer {
            Some(layer) => layer.as_str(),
            None => state_layer.get(transition.to.as_str()).copied().unwrap_or(""),
        };
        // `from` may be "*" (any state of the layer); `to` must be a real state.
        let mut ends = vec![transition.to.as_str()];
        if transition.from != "*" && transition.from != transition.to {
            ends.insert(0, transition.from.as_str());
        }
        for end in ends {
            match state_layer.get(end) {
                None => out.push(format!("{name}: there's no state \"{end}\".")),
                Some(on) if *on != layer => {
                    out.push(format!("{name} {}, but state \"{end}\" {}.", on_layer(layer), on_layer(on)))
                }
                _ => {}
            }
        }
        if layer_by_id.get(layer).is_some_and(|found| found.blend.is_some()) {
            out.push(format!("{name} is on layer \"{layer}\", which follows a blend, so it never runs."));
        }
        if let Some(curve) = &transition.curve {
            if Curve::parse(curve).is_none() {
                out.push(format!(
                    "{name} has curve \"{curve}\"; use linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2) or spring(bounce)."
                ));
            }
        }
        if let Some(duration) = transition.duration {
            if duration < 0.0 {
                out.push(format!("{name} has a negative duration."));
            }
        }
        if let Some(when) = &transition.when {
            let when = trim_spaces(when);
            if !when.is_empty() {
                out.extend(condition_problems(when, &name, &input_by_id));
            }
        }
    }
    out
}

fn condition_problems(when: &str, name: &str, inputs: &BTreeMap<&str, &InputSpec>) -> Vec<String> {
    let Some(condition) = Condition::parse(when) else {
        return vec![format!(
            "{name} has when \"{when}\", which can't be read; use an input id, or a comparison like \"theme == purple\"."
        )];
    };
    let Some(input) = inputs.get(condition.input.as_str()) else {
        return vec![format!("{name} waits on input \"{}\", which isn't declared in inputs.", condition.input)];
    };
    let (Some(op), Some(value)) = (condition.op, condition.value.as_ref()) else { return Vec::new() };
    if input.kind == InputKind::Trigger {
        return vec![format!(
            "{name} compares trigger \"{}\"; a trigger only fires, so use when \"{}\".",
            input.id, input.id
        )];
    }
    if input.kind == InputKind::Choice && matches!(op, CompareOp::Equal | CompareOp::NotEqual) {
        if let (Some(options), ConditionValue::Text(word)) = (&input.options, value) {
            if !options.is_empty() && !options.contains(word) {
                return vec![format!(
                    "{name} compares \"{}\" with \"{word}\", which isn't one of its options ({}).",
                    input.id,
                    options.join(", ")
                )];
            }
        }
    }
    Vec::new()
}

/// Why a value can't go in a dial, or `None` when it can. Range doesn't count: values are clamped.
fn type_problem(value: &Value, dial: &DialSpec) -> Option<String> {
    let problem = match dial.kind {
        DialType::Number => value.as_f64().is_none().then_some("which should be a number"),
        DialType::Bool => value.as_bool().is_none().then_some("which should be true or false"),
        DialType::Color => (!is_color(value)).then_some("which isn't a \"#rrggbb\" or \"#rrggbbaa\" colour"),
        DialType::Seed => value.as_str().is_none().then_some("which should be a string"),
        DialType::Choice => {
            let options: &[String] = dial.options.as_deref().unwrap_or(&[]);
            let fits = value.as_str().is_some_and(|text| options.iter().any(|option| option == text));
            if fits {
                None
            } else {
                return Some(format!("which isn't one of its options ({})", options.join(", ")));
            }
        }
    };
    problem.map(str::to_string)
}

// MARK: - look.check

/// `look.check` and `dotwork check` (`LookCheck.run`): read a look folder the way the app does and
/// say what's wrong. The result is `{ folder, name?, ok, problems, unknownKeys }`; `ok` is true when
/// there are neither problems nor unknown keys. A path to `look.json` means its folder.
pub fn look_check(folder: &Path) -> Value {
    let mut folder = standardized(folder);
    if folder.file_name() == Some(OsStr::new(LOOK_FILE)) {
        folder.pop();
    }
    let shown = folder.to_string_lossy().into_owned();
    let mut fields = Map::new();
    fields.insert("folder".to_string(), Value::from(shown.clone()));

    let Ok(bytes) = std::fs::read(folder.join(LOOK_FILE)) else {
        return check_result(fields, vec![format!("No look.json in {shown}")], Vec::new());
    };
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return check_result(fields, vec!["look.json: The file isn't UTF-8 text.".to_string()], Vec::new()),
    };
    let look = match Look::from_json(&text) {
        Ok(look) => look,
        Err(error) => return check_result(fields, vec![format!("look.json: {error}")], Vec::new()),
    };
    fields.insert("name".to_string(), Value::from(look.name.clone()));
    let mut unknown = detect_unknown_keys(&text, LOOK_FILE);

    let mut problems = Vec::new();
    let mut graph = None;
    if let Ok(bytes) = std::fs::read(folder.join(GRAPH_FILE)) {
        let decoded = String::from_utf8(bytes)
            .map_err(|_| "The file isn't UTF-8 text.".to_string())
            .and_then(|text| GraphSpec::from_json(&text).map(|graph| (graph, text)).map_err(|error| error.to_string()));
        match decoded {
            Ok((decoded, text)) => {
                graph = Some(decoded);
                unknown.extend(detect_unknown_keys(&text, GRAPH_FILE));
            }
            Err(message) => problems.push(format!("graph.json: {message}")),
        }
    }
    problems.extend(LookValidator::problems(&look, graph.as_ref()));
    check_result(fields, problems, unknown)
}

fn check_result(mut fields: Map<String, Value>, problems: Vec<String>, unknown: Vec<String>) -> Value {
    fields.insert("ok".to_string(), Value::Bool(problems.is_empty() && unknown.is_empty()));
    fields.insert("problems".to_string(), Value::from(problems));
    fields.insert("unknownKeys".to_string(), Value::from(unknown));
    Value::Object(fields)
}

/// Absolute, with `.` and `..` resolved by name (Foundation's `standardizedFileURL`).
fn standardized(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Keys the reader ignores, which is how a misspelled optional key (`"lable"`) looks: paths like
/// `look.json: dials[2].lable`. A key counts as unknown when putting a nonsense value in its place
/// still reads as the same thing. `file_name` picks the reader (`look.json` or `graph.json`, by its
/// last path component) and starts every path; any other file has none.
pub fn detect_unknown_keys(raw_json: &str, file_name: &str) -> Vec<String> {
    match Path::new(file_name).file_name().and_then(OsStr::to_str) {
        Some(LOOK_FILE) => probe_keys(raw_json, file_name, &|value| Look::from_value(value).ok().map(known_look)),
        Some(GRAPH_FILE) => {
            probe_keys(raw_json, file_name, &|value| GraphSpec::from_value(value).ok().map(known_graph))
        }
        _ => Vec::new(),
    }
}

const PROBE: &str = "\u{1}dotwork-probe";

enum Step {
    Key(String),
    Index(usize),
}

fn probe_keys<T: PartialEq>(raw: &str, file: &str, decode: &dyn Fn(Value) -> Option<T>) -> Vec<String> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else { return Vec::new() };
    let Some(base) = decode(root.clone()) else { return Vec::new() };
    let mut found = Vec::new();
    let mut path = Vec::new();
    probe_walk(&root, &root, &mut path, &base, decode, file, &mut found);
    found
}

fn probe_walk<T: PartialEq>(
    root: &Value,
    here: &Value,
    path: &mut Vec<Step>,
    base: &T,
    decode: &dyn Fn(Value) -> Option<T>,
    file: &str,
    found: &mut Vec<String>,
) {
    match here {
        Value::Object(fields) => {
            for (key, child) in fields {
                path.push(Step::Key(key.clone()));
                let mut probed = root.clone();
                if let Some(slot) = slot_at(&mut probed, path) {
                    *slot = Value::from(PROBE);
                }
                if decode(probed).as_ref() == Some(base) {
                    found.push(format!("{file}: {}", describe_path(path)));
                } else {
                    probe_walk(root, child, path, base, decode, file, found);
                }
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(Step::Index(index));
                probe_walk(root, item, path, base, decode, file, found);
                path.pop();
            }
        }
        _ => {}
    }
}

fn slot_at<'v>(value: &'v mut Value, path: &[Step]) -> Option<&'v mut Value> {
    let mut here = value;
    for step in path {
        here = match (step, here) {
            (Step::Key(key), Value::Object(fields)) => fields.get_mut(key)?,
            (Step::Index(index), Value::Array(items)) => items.get_mut(*index)?,
            _ => return None,
        };
    }
    Some(here)
}

fn describe_path(path: &[Step]) -> String {
    let mut out = String::new();
    for step in path {
        match step {
            Step::Key(key) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            Step::Index(index) => out.push_str(&format!("[{index}]")),
        }
    }
    out
}

/// What the app reads of a look: the same look with every unknown map emptied.
fn known_look(mut look: Look) -> Look {
    look.unknown.clear();
    look.outputs.iter_mut().for_each(|output| output.unknown.clear());
    look.dials.iter_mut().for_each(|dial| dial.unknown.clear());
    look.inputs.iter_mut().flatten().for_each(|input| input.unknown.clear());
    look.states.iter_mut().flatten().for_each(|state| state.unknown.clear());
    look.transitions.iter_mut().flatten().for_each(|transition| transition.unknown.clear());
    for layer in look.layers.iter_mut().flatten() {
        layer.unknown.clear();
        if let Some(blend) = &mut layer.blend {
            blend.unknown.clear();
        }
    }
    look
}

/// What the app reads of a node view: the same graph with every unknown map emptied.
fn known_graph(mut graph: GraphSpec) -> GraphSpec {
    graph.unknown.clear();
    graph.nodes.iter_mut().for_each(|node| node.unknown.clear());
    graph.wires.iter_mut().for_each(|wire| wire.unknown.clear());
    graph
}
