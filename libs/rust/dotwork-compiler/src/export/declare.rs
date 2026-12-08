//! Typed declarations from a bundle's `PublicInterface` (docs/export-and-player-api.md, section 3.1,
//! and fourthplaces/dotwork#1): `--types` TypeScript, `--swift` Swift, `--kotlin` Kotlin.
//!
//! Each reads the same [`Surface`]: the public params (with their module's type, choices and sweet
//! range), colour roles, slots, scenes, the state layers of every node, drivers and cues. Parts have
//! no schema yet, so `parts` is `never` and the native files declare none.
//!
//! The output is deterministic: the interface's order, nothing timestamped. Every id becomes a valid
//! identifier in the target language (keywords escaped, leading digits prefixed, ids that land on the
//! same identifier suffixed `2`, `3`, ...), and the id itself is always written as an escaped string
//! literal, so what a host passes is exactly the bundle's id. An id repeated within one list is an
//! error.

use std::collections::BTreeSet;

use dotwork_runtime::schema::{DotworkBundle, ParamSpec, ParamType, PressKind, SlotKind};

use crate::export::error::{ExportError, Result};

/// One public param, with what its module says about it.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceParam {
    pub id: String,
    pub kind: ParamType,
    pub options: Vec<String>,
    /// `[min, max]` of a `sweet_range` press policy.
    pub sweet: Option<(f64, f64)>,
}

/// One state layer and its states.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceLayer {
    /// The layer id, or `node/layer` when two nodes have a layer of that id.
    pub id: String,
    pub states: Vec<String>,
}

/// Everything a host may name, from the bundle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Surface {
    pub params: Vec<SurfaceParam>,
    pub roles: Vec<String>,
    pub slots: Vec<(String, SlotKind)>,
    pub scenes: Vec<String>,
    pub states: Vec<SurfaceLayer>,
    pub drivers: Vec<String>,
    pub cues: Vec<String>,
}

fn unique<'a>(what: &str, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(ExportError::Declaration(format!("The skin's interface has {what} \"{id}\" twice.")));
        }
    }
    Ok(())
}

impl Surface {
    pub fn of(bundle: &DotworkBundle) -> Result<Surface> {
        let skin = &bundle.skin;
        let document = &skin.document;
        let interface = &document.interface;
        let spec_of = |node: &str, param: &str| -> Option<&ParamSpec> {
            let node = document.node(node)?;
            skin.modules.get(&node.module)?.param(param)
        };
        let mut surface = Surface::default();
        for param in &interface.params {
            let spec = spec_of(&param.target.node, &param.target.param).ok_or_else(|| {
                ExportError::Declaration(format!(
                    "Public param \"{}\" points at \"{}\" on node \"{}\", which the skin doesn't have.",
                    param.id, param.target.param, param.target.node
                ))
            })?;
            let sweet = spec.press.as_ref().and_then(|press| match (&press.policy, press.min, press.max) {
                (PressKind::SweetRange, Some(min), Some(max)) => Some((min, max)),
                _ => None,
            });
            surface.params.push(SurfaceParam {
                id: param.id.clone(),
                kind: spec.kind.clone(),
                options: spec.options.clone().unwrap_or_default(),
                sweet,
            });
        }
        surface.roles = interface.roles.iter().map(|role| role.role.clone()).collect();
        surface.slots = interface.slots.iter().map(|slot| (slot.id.clone(), slot.kind.clone())).collect();
        surface.scenes = document.scenes.iter().map(|scene| scene.id.clone()).collect();
        surface.drivers = interface.drivers.iter().map(|driver| driver.id.clone()).collect();
        surface.cues = interface.cues.iter().map(|cue| cue.id.clone()).collect();
        let mut layers: Vec<(String, String, Vec<String>)> = Vec::new();
        for node in &document.nodes {
            let Some(module) = skin.modules.get(&node.module) else { continue };
            for layer in module.layers.iter().flatten() {
                let states = module
                    .states
                    .iter()
                    .flatten()
                    .filter(|state| state.layer.as_deref() == Some(layer.id.as_str()))
                    .map(|state| state.id.clone())
                    .collect();
                layers.push((node.id.clone(), layer.id.clone(), states));
            }
        }
        for (node, layer, states) in &layers {
            let shared = layers.iter().filter(|(_, other, _)| other == layer).count() > 1;
            let id = if shared { format!("{node}/{layer}") } else { layer.clone() };
            surface.states.push(SurfaceLayer { id, states: states.clone() });
        }
        unique("param", surface.params.iter().map(|param| param.id.as_str()))?;
        unique("role", surface.roles.iter().map(String::as_str))?;
        unique("slot", surface.slots.iter().map(|(id, _)| id.as_str()))?;
        unique("scene", surface.scenes.iter().map(String::as_str))?;
        unique("state layer", surface.states.iter().map(|layer| layer.id.as_str()))?;
        unique("driver", surface.drivers.iter().map(String::as_str))?;
        unique("cue", surface.cues.iter().map(String::as_str))?;
        for param in &surface.params {
            unique(&format!("an option of param \"{}\":", param.id), param.options.iter().map(String::as_str))?;
        }
        for layer in &surface.states {
            unique(&format!("a state of layer \"{}\":", layer.id), layer.states.iter().map(String::as_str))?;
        }
        Ok(surface)
    }
}

/// The words of an id: runs of ASCII letters and digits, split at other characters and at a lower to
/// upper case step (`inkColor` -> `ink`, `Color`).
fn words(id: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    for c in id.chars() {
        if !c.is_ascii_alphanumeric() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            previous_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && previous_lower && !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        current.push(c);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()).unwrap_or_default()
}

/// `gull-book` -> `GullBook`. An id with no letters or digits gives `fallback`; a leading digit gets an
/// underscore.
pub fn pascal_case(id: &str, fallback: &str) -> String {
    let joined: String = words(id).iter().map(|word| capitalized(word)).collect();
    lead(if joined.is_empty() { fallback.to_string() } else { joined })
}

/// `ink-color` -> `inkColor`.
pub fn camel_case(id: &str, fallback: &str) -> String {
    let parts = words(id);
    let mut out = String::new();
    for (index, word) in parts.iter().enumerate() {
        if index == 0 {
            out.push_str(&word.to_ascii_lowercase());
        } else {
            out.push_str(&capitalized(word));
        }
    }
    lead(if out.is_empty() { fallback.to_string() } else { out })
}

/// `inkColor` -> `INK_COLOR`.
pub fn upper_snake_case(id: &str, fallback: &str) -> String {
    let joined = words(id).iter().map(|word| word.to_ascii_uppercase()).collect::<Vec<_>>().join("_");
    lead(if joined.is_empty() { fallback.to_string() } else { joined })
}

fn lead(name: String) -> String {
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{name}")
    } else {
        name
    }
}

/// Gives each name a unique spelling, in order: the second `foo` is `foo2`, then `foo3`; a name already
/// taken by an earlier one (including a suffixed one) moves on. `reserved` names are never given.
fn deduplicate(names: Vec<String>, reserved: &[&str]) -> Vec<String> {
    let mut taken: BTreeSet<String> = reserved.iter().map(|name| name.to_string()).collect();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let mut candidate = name.clone();
        let mut n = 2;
        while taken.contains(&candidate) {
            candidate = format!("{name}{n}");
            n += 1;
        }
        taken.insert(candidate.clone());
        out.push(candidate);
    }
    out
}

/// A line comment's text: no line breaks or other control characters.
fn comment(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// A number for a comment: integers without `.0`.
fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn escape_into(out: &mut String, c: char, quote: char, extra: &[char]) {
    match c {
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        c if c == quote || extra.contains(&c) => {
            out.push('\\');
            out.push(c);
        }
        c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
        c => out.push(c),
    }
}

// ---------------------------------------------------------------- TypeScript

/// A TypeScript string literal in single quotes.
pub fn ts_string(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => match c {
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push_str(&format!("\\u{:04x}", c as u32)),
            },
            c => escape_into(&mut out, c, '\'', &[]),
        }
    }
    out.push('\'');
    out
}

/// A property key: bare when it is an identifier, else a string literal.
fn ts_key(id: &str) -> String {
    let mut chars = id.chars();
    let identifier = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if identifier {
        id.to_string()
    } else {
        ts_string(id)
    }
}

fn ts_union(ids: &[String]) -> String {
    if ids.is_empty() {
        "never".to_string()
    } else {
        ids.iter().map(|id| ts_string(id)).collect::<Vec<_>>().join(" | ")
    }
}

fn ts_object(fields: &[(String, String, Option<String>)], indent: &str) -> String {
    if fields.is_empty() {
        return "Record<string, never>".to_string();
    }
    let mut out = String::from("{\n");
    for (key, kind, note) in fields {
        out.push_str(&format!("{indent}  {}?: {kind};", ts_key(key)));
        if let Some(note) = note {
            out.push_str(&format!(" // {}", comment(note)));
        }
        out.push('\n');
    }
    out.push_str(indent);
    out.push('}');
    out
}

fn ts_param_type(param: &SurfaceParam) -> String {
    match param.kind {
        ParamType::Number => "number".to_string(),
        ParamType::Bool => "boolean".to_string(),
        ParamType::Color | ParamType::Seed => "string".to_string(),
        ParamType::Choice => ts_union(&param.options),
        ParamType::Vec2 => "[number, number]".to_string(),
        ParamType::Vec3 => "[number, number, number]".to_string(),
        _ => "unknown".to_string(),
    }
}

fn sweet_note(param: &SurfaceParam) -> Option<String> {
    param.sweet.map(|(min, max)| format!("sweet: [{}, {}]", number(min), number(max)))
}

/// The `.d.ts` beside a `.dotwork` (section 3.1). `name` is the art's name (`currents` ->
/// `CurrentsConfig`).
pub fn typescript(bundle: &DotworkBundle, name: &str) -> Result<String> {
    let surface = Surface::of(bundle)?;
    let config = format!("{}Config", pascal_case(name, "Art"));
    let params: Vec<_> = surface.params.iter().map(|p| (p.id.clone(), ts_param_type(p), sweet_note(p))).collect();
    let roles: Vec<_> = surface.roles.iter().map(|id| (id.clone(), "string".to_string(), None)).collect();
    let slots: Vec<_> = surface
        .slots
        .iter()
        .map(|(id, kind)| (id.clone(), if *kind == SlotKind::Text { "string" } else { "unknown" }.to_string(), None))
        .collect();
    let states: Vec<_> = surface.states.iter().map(|layer| (layer.id.clone(), ts_union(&layer.states), None)).collect();
    let drivers: Vec<_> = surface.drivers.iter().map(|id| (id.clone(), "number".to_string(), None)).collect();
    Ok(format!(
        "// Generated by dotwork-export from {}. Do not edit.\n\
         import type {{ DotworkBundleRef }} from '@dotwork/player';\n\n\
         export interface {config} {{\n  params: {};\n  roles: {};\n  slots: {};\n  scenes: {};\n  states: {};\n  drivers: {};\n  cues: {};\n  parts: never;\n}}\n\n\
         declare const bundle: DotworkBundleRef<{config}>;\nexport default bundle;\n",
        comment(&bundle.skin.document.id),
        ts_object(&params, "  "),
        ts_object(&roles, "  "),
        ts_object(&slots, "  "),
        ts_union(&surface.scenes),
        ts_object(&states, "  "),
        ts_object(&drivers, "  "),
        ts_union(&surface.cues),
    ))
}

// ---------------------------------------------------------------- Swift

const SWIFT_KEYWORDS: &[&str] = &[
    "associatedtype", "class", "deinit", "enum", "extension", "fileprivate", "func", "import", "init", "inout",
    "internal", "let", "open", "operator", "private", "precedencegroup", "protocol", "public", "rethrows", "static",
    "struct", "subscript", "typealias", "var", "break", "case", "catch", "continue", "default", "defer", "do", "else",
    "fallthrough", "for", "guard", "if", "in", "repeat", "return", "throw", "switch", "where", "while", "Any", "as",
    "await", "false", "is", "nil", "self", "Self", "super", "throws", "true", "try", "_",
];
/// Names a `String` enum case or `Params` property can't take even in backticks, or that hide a member
/// the enum already has.
const SWIFT_TAKEN: &[&str] = &["self", "Self", "init", "Type", "Protocol", "rawValue", "allCases", "hashValue", "description"];

/// A Swift string literal.
pub fn swift_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\0' => out.push_str("\\0"),
            c => escape_into(&mut out, c, '"', &[]),
        }
    }
    out.push('"');
    out
}

fn swift_name(name: &str) -> String {
    if SWIFT_KEYWORDS.contains(&name) {
        format!("`{name}`")
    } else {
        name.to_string()
    }
}

/// Case names for ids: camelCase, names Swift won't take moved aside with `_`, then made unique.
fn swift_cases(ids: &[String]) -> Vec<String> {
    let names = ids
        .iter()
        .map(|id| {
            let name = camel_case(id, "value");
            if SWIFT_TAKEN.contains(&name.as_str()) {
                format!("{name}_")
            } else {
                name
            }
        })
        .collect();
    deduplicate(names, &[])
}

fn swift_type_names(ids: &[String], reserved: &[&str]) -> Vec<String> {
    let names = ids
        .iter()
        .map(|id| {
            let name = pascal_case(id, "Value");
            if SWIFT_TAKEN.contains(&name.as_str()) || SWIFT_KEYWORDS.contains(&name.as_str()) {
                format!("{name}_")
            } else {
                name
            }
        })
        .collect();
    deduplicate(names, reserved)
}

fn swift_enum(out: &mut String, indent: &str, name: &str, ids: &[String]) {
    if ids.is_empty() {
        out.push_str(&format!("{indent}public enum {name} {{}}\n"));
        return;
    }
    out.push_str(&format!("{indent}public enum {name}: String, CaseIterable, Sendable {{\n"));
    for (id, case) in ids.iter().zip(swift_cases(ids)) {
        out.push_str(&format!("{indent}    case {} = {}\n", swift_name(&case), swift_string(id)));
    }
    out.push_str(&format!("{indent}}}\n"));
}

/// `--swift`: an `enum <Name>Art` with a `String` enum per list (the raw value is the bundle's id),
/// `States` and `Choices` namespaces, and a `Params` struct of optional typed values.
pub fn swift(bundle: &DotworkBundle, name: &str) -> Result<String> {
    let surface = Surface::of(bundle)?;
    let art = format!("{}Art", pascal_case(name, "Dotwork"));
    let mut out = format!("// Generated by dotwork-export from {}. Do not edit.\n\n", comment(&bundle.skin.document.id));
    out.push_str(&format!("public enum {art} {{\n"));
    let ids = |list: &[SurfaceParam]| list.iter().map(|param| param.id.clone()).collect::<Vec<_>>();
    swift_enum(&mut out, "    ", "Param", &ids(&surface.params));
    swift_enum(&mut out, "    ", "Role", &surface.roles);
    swift_enum(&mut out, "    ", "Slot", &surface.slots.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
    swift_enum(&mut out, "    ", "Scene", &surface.scenes);
    swift_enum(&mut out, "    ", "Cue", &surface.cues);
    swift_enum(&mut out, "    ", "Driver", &surface.drivers);
    out.push_str("    public enum States {\n");
    let layer_ids: Vec<String> = surface.states.iter().map(|layer| layer.id.clone()).collect();
    for (layer, type_name) in surface.states.iter().zip(swift_type_names(&layer_ids, &[])) {
        swift_enum(&mut out, "        ", &type_name, &layer.states);
    }
    out.push_str("    }\n    public enum Choices {\n");
    let choices: Vec<&SurfaceParam> = surface.params.iter().filter(|param| param.kind == ParamType::Choice).collect();
    let choice_types = swift_type_names(&choices.iter().map(|param| param.id.clone()).collect::<Vec<_>>(), &[]);
    for (param, type_name) in choices.iter().zip(&choice_types) {
        swift_enum(&mut out, "        ", type_name, &param.options);
    }
    out.push_str("    }\n    public struct Params: Sendable, Equatable {\n");
    let properties = swift_cases(&ids(&surface.params));
    let mut choice_index = 0;
    for (param, property) in surface.params.iter().zip(&properties) {
        let kind = match param.kind {
            ParamType::Number => "Double".to_string(),
            ParamType::Bool => "Bool".to_string(),
            ParamType::Color | ParamType::Seed => "String".to_string(),
            ParamType::Choice => {
                let name = format!("Choices.{}", choice_types[choice_index]);
                choice_index += 1;
                name
            }
            ParamType::Vec2 | ParamType::Vec3 => "[Double]".to_string(),
            _ => {
                out.push_str(&format!("        // {}: type {} has no Swift type here\n", comment(&param.id), comment(param.kind.as_str())));
                continue;
            }
        };
        if let Some(note) = sweet_note(param) {
            out.push_str(&format!("        /// {}\n", comment(&note)));
        }
        out.push_str(&format!("        public var {}: {kind}? = nil\n", swift_name(property)));
    }
    out.push_str("        public init() {}\n    }\n}\n");
    Ok(out)
}

// ---------------------------------------------------------------- Kotlin

const KOTLIN_KEYWORDS: &[&str] = &[
    "as", "break", "class", "continue", "do", "else", "false", "for", "fun", "if", "in", "interface", "is", "null",
    "object", "package", "return", "super", "this", "throw", "true", "try", "typealias", "typeof", "val", "var", "when",
    "while",
];

/// A Kotlin string literal (`$` escaped, so nothing is templated).
pub fn kotlin_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\u{8}' => out.push_str("\\b"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => match c {
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push_str(&format!("\\u{:04x}", c as u32)),
            },
            c => escape_into(&mut out, c, '"', &['$']),
        }
    }
    out.push('"');
    out
}

fn kotlin_name(name: &str) -> String {
    if KOTLIN_KEYWORDS.contains(&name) {
        format!("`{name}`")
    } else {
        name.to_string()
    }
}

fn kotlin_enum(out: &mut String, indent: &str, name: &str, ids: &[String]) {
    if ids.is_empty() {
        out.push_str(&format!("{indent}enum class {name}(val id: String)\n"));
        return;
    }
    out.push_str(&format!("{indent}enum class {name}(val id: String) {{\n"));
    let entries = deduplicate(ids.iter().map(|id| upper_snake_case(id, "VALUE")).collect(), &[]);
    for (id, entry) in ids.iter().zip(entries) {
        out.push_str(&format!("{indent}    {entry}({}),\n", kotlin_string(id)));
    }
    out.push_str(&format!("{indent}}}\n"));
}

fn kotlin_package(package: &str) -> Result<String> {
    for part in package.split('.') {
        let mut chars = part.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid || KOTLIN_KEYWORDS.contains(&part) {
            return Err(ExportError::Declaration(format!(
                "\"{package}\" isn't a Kotlin package name: each part is a letter or _, then letters, digits or _, and not a keyword."
            )));
        }
    }
    Ok(format!("package {package}\n\n"))
}

/// `--kotlin`: an `object <Name>Art` with an enum class per list (`id` is the bundle's id), `States` and
/// `Choices` objects, and a `Params` data class of optional typed values.
pub fn kotlin(bundle: &DotworkBundle, name: &str, package: Option<&str>) -> Result<String> {
    let surface = Surface::of(bundle)?;
    let art = format!("{}Art", pascal_case(name, "Dotwork"));
    let mut out = format!("// Generated by dotwork-export from {}. Do not edit.\n", comment(&bundle.skin.document.id));
    out.push_str(&match package {
        Some(package) => kotlin_package(package)?,
        None => "\n".to_string(),
    });
    out.push_str(&format!("object {art} {{\n"));
    let ids: Vec<String> = surface.params.iter().map(|param| param.id.clone()).collect();
    kotlin_enum(&mut out, "    ", "Param", &ids);
    kotlin_enum(&mut out, "    ", "Role", &surface.roles);
    kotlin_enum(&mut out, "    ", "Slot", &surface.slots.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
    kotlin_enum(&mut out, "    ", "Scene", &surface.scenes);
    kotlin_enum(&mut out, "    ", "Cue", &surface.cues);
    kotlin_enum(&mut out, "    ", "Driver", &surface.drivers);
    out.push_str("    object States {\n");
    let layer_types = deduplicate(surface.states.iter().map(|layer| pascal_case(&layer.id, "Value")).collect(), &[]);
    for (layer, type_name) in surface.states.iter().zip(&layer_types) {
        kotlin_enum(&mut out, "        ", type_name, &layer.states);
    }
    out.push_str("    }\n    object Choices {\n");
    let choices: Vec<&SurfaceParam> = surface.params.iter().filter(|param| param.kind == ParamType::Choice).collect();
    let choice_types = deduplicate(choices.iter().map(|param| pascal_case(&param.id, "Value")).collect(), &[]);
    for (param, type_name) in choices.iter().zip(&choice_types) {
        kotlin_enum(&mut out, "        ", type_name, &param.options);
    }
    out.push_str("    }\n");
    let properties = deduplicate(ids.iter().map(|id| camel_case(id, "value")).collect(), &[]);
    let mut fields = Vec::new();
    let mut choice_index = 0;
    for (param, property) in surface.params.iter().zip(&properties) {
        let kind = match param.kind {
            ParamType::Number => "Double".to_string(),
            ParamType::Bool => "Boolean".to_string(),
            ParamType::Color | ParamType::Seed => "String".to_string(),
            ParamType::Choice => {
                let name = format!("Choices.{}", choice_types[choice_index]);
                choice_index += 1;
                name
            }
            ParamType::Vec2 | ParamType::Vec3 => "List<Double>".to_string(),
            _ => continue,
        };
        let note = sweet_note(param).map(|note| format!(" // {}", comment(&note))).unwrap_or_default();
        fields.push(format!("        val {}: {kind}? = null,{note}", kotlin_name(property)));
    }
    if fields.is_empty() {
        out.push_str("    class Params\n");
    } else {
        out.push_str(&format!("    data class Params(\n{}\n    )\n", fields.join("\n")));
    }
    out.push_str("}\n");
    Ok(out)
}
